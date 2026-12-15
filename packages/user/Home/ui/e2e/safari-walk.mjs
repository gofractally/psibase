// THE SAFARI WALK: a new person, in WebKit, signs up with a passkey and is in Home as themselves with nothing more
// to press; opens the wallet from Home and it acts as them; sends a transaction; signs out and in again by passkey;
// and the wallet is theirs again. Twice: on a wide window, and on a phone's (390x844, touch, every press a tap).
//
//   PSIBASE_HOST=<the network's name> node safari-walk.mjs <port>
//     ENGINE=webkit|chromium   (webkit)   the same walk in Chromium says a failure is the pages', not WebKit's
//     VIEWS=wide,phone         (both)
//     STEPS=sign-up            (all)      only the sign-up and what Home says after it
//     LIMIT=<ms for one view>  (240000)   the walk ENDS at its limit, saying where it was: it never waits on
//     PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core> (else: resolved from where this is run)
//     PSIBASE_CA=<the DIRECTORY of the chain's certificate authority> (Chromium: the node's key is pinned from it)
//
// THE NAME MATTERS. WebKit treats every `<app>.<name>.localhost` as a site of its own, and `<app>.<name>.lvh.me`
// (or any real name) as one site: the two are different browsers to the sign-in. Run it on the name under test.
//
// WHAT STANDS IN FOR SAFARI HERE, and is not Safari:
//   - THE PASSKEY is Vault/e2e/soft-passkey.mjs: script in place of `navigator.credentials`, no dialog, no password
//     manager, no rule of the browser's about who may ask. (WebKit in Playwright has no passkey device to drive.)
//     It refuses a request from a page nobody pressed anything on, as a browser that wants a touch first does.
//   - THE CERTIFICATE is accepted by the browser being told to (`ignoreHTTPSErrors`); nothing is put in a keychain.
//     WebKit under Playwright does not extend that to a SHARED WORKER's first contact with a host (seen: its
//     request, or its socket, fails until a document has asked that host; a document and a dedicated worker are
//     not held so). The host of client plugins runs in a shared worker, so, in WebKit only, its script is given a
//     few lines in front (`firstContact`): a request of the worker's that has no answer has a document of the
//     same origin ask that host once (a synchronous request; for the events host a socket), and is made again.
//     A browser that trusts the certificate (Safari with a real one) never takes that path, and the walk says
//     nothing of whether Safari's worker reaches every host. Chromium is told the node's public key instead (as
//     lib.mjs does) and takes none of it.
//   - A POPUP BLOCKER is not there: the vault's window that the invitation's page opens always opens here. Whether
//     iOS opens it is only seen on a phone.
//   - A PHONE is a window of a phone's size with touch; it is not iOS (no on-screen keyboard, no Safari chrome).
//
// WHAT IT HOLDS (each is a line "ok"/"FAIL"; the first failure ends the view):
//   1. sign-up from Home's own button ends IN HOME AS THE PERSON, and the walk pressed nothing that a person who
//      had just signed up should not have to: no "Continue as", no "Sign in here as", no name typed twice.
//   2. the node refused nothing on the way (no 4xx to the two posts a sign-in ends with), and Home does not say
//      that this browser cannot act as them.
//   3. going to the wallet, which a new account does not have yet: the App Store's page for it, in Home's dock,
//      adds it as them (their first transaction), and the wallet opens with their balance (a read the network
//      answers only to them).
//   4. a Send from the wallet: one transaction, taken; the balance is one less.
//   5. signing out ends in Home as nobody; signing in again ends in Home as the person (a passkey, where the vault
//      asks for one, is asked AT THE VAULT'S PAGE and nowhere else); the wallet shows the balance again and a
//      second Send is taken.
import { createRequire } from "node:module";
import fs from "node:fs";
import path from "node:path";
import tls from "node:tls";
import { createHash } from "node:crypto";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: PSIBASE_HOST=<name> node safari-walk.mjs <port>   (there is no default port)");
    process.exit(2);
}
const name = process.env.PSIBASE_HOST;
if (!name) {
    console.error("PSIBASE_HOST is not set: the walk is of ONE name, and the name decides what WebKit does");
    process.exit(2);
}
const root = `${name}:${port}`;
const originOf = (app) => `https://${app}.${root}`;
const HOME = originOf("home");
const engineName = process.env.ENGINE ?? "webkit";
const VIEWS = { wide: { viewport: { width: 1280, height: 900 } }, phone: { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true } };
const views = (process.env.VIEWS ?? "wide,phone").split(",");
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
    return ["--disable-features=LocalNetworkAccessChecks", `--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, `--host-resolver-rules=MAP ${name} 127.0.0.1, MAP *.${name} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`];
};

/** WebKit under Playwright only: see THE CERTIFICATE at the head of this file. */
const firstContact = async (context) => {
    if (engineName !== "webkit") return;
    const inWorker = () => {
        const channel = new BroadcastChannel("walk-first-contact");
        const waiting = new Map();
        let n = 0;
        channel.onmessage = (e) => waiting.get(e.data?.done)?.();
        // (The host's socket, which the worker opens later: its host is asked now. And what becomes of each socket is said.)
        channel.postMessage({ ask: ++n, origin: self.location.origin.replace("//supervisor.", "//x-events.") });
        const Socket = self.WebSocket;
        self.WebSocket = class extends Socket {
            constructor(...args) {
                super(...args);
                this.addEventListener("error", () => channel.postMessage({ note: `the worker's socket to ${args[0]} failed` }));
            }
        };
        const real = self.fetch;
        self.fetch = async (...args) => {
            try {
                return await real(...args);
            } catch (e) {
                // (A request that failed, and not one the node refused: it has no answer at all.)
                const url = String(args[0]?.url ?? args[0]);
                const origin = new URL(url, self.location.href).origin;
                const mine = ++n;
                await new Promise((done) => {
                    waiting.set(mine, done);
                    setTimeout(done, 5000);
                    channel.postMessage({ ask: mine, origin });
                });
                waiting.delete(mine);
                return real(...args).catch((again) => {
                    channel.postMessage({ note: `a request of the worker's failed again after a document asked its host: ${url.slice(0, 100)} (${again.message})` });
                    throw again;
                });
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
            if (e.data?.note) console.warn(`walk: ${e.data.note}`);
            if (!e.data?.ask) return;
            // (The events host is reached by a socket: a socket of the document's own is what lets the worker's through.)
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
            // (A SYNCHRONOUS request: the worker reaches the host after this one, and not after a `fetch`. Seen, not explained.)
            let how;
            try {
                const ask = new XMLHttpRequest();
                ask.open("GET", `${e.data.origin}/common/chainid`, false);
                ask.send();
                how = `answered ${ask.status}`;
            } catch (x) {
                how = `could not be asked: ${x.message}`;
            }
            if (!how.startsWith("answered")) console.warn(`walk: ${e.data.origin} asked by a document for the worker: ${how}`);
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

let failed = 0;
let passed = 0;

const walk = async (view) => {
    const touch = VIEWS[view].hasTouch === true;
    const context = await browser.newContext({ ...VIEWS[view], ignoreHTTPSErrors: engineName === "webkit" });
    const device = await softPasskeys(context, { prf: true, needsPress: true });
    await firstContact(context);
    const A = `s${rand()}${view === "phone" ? "ph" : "wd"}`;
    /** What the node refused, of what a sign-in ends with; and every page's console errors, for a failure's report. */
    const refused = [];
    const said = [];
    const went = [];
    context.on("page", (page) => {
        page.on("framenavigated", (f) => {
            if (f === page.mainFrame()) went.push(f.url());
        });
        page.on("response", (r) => {
            const u = new URL(r.url());
            if (r.status() >= 400 && r.request().method() === "POST" && ["/common/accept-session", "/common/enter"].includes(u.pathname)) refused.push(`${r.status()} POST ${u.host.split(".")[0]}${u.pathname}`);
            if (r.status() >= 400) said.push(`${r.status()} ${r.request().method()} ${u.host.split(".")[0]}${u.pathname}`);
        });
        page.on("console", (m) => {
            if (process.env.WALK_DEBUG && m.text().startsWith("walk:")) console.log(`     (${m.text()})`);
            if (m.type() === "error" || m.type() === "warning") said.push(`${m.type()}: ${m.text().slice(0, 200)}`);
        });
    });
    let page = await context.newPage();
    /** A press as this view's person makes it: a tap on a phone, a click with a mouse. Never a hover. */
    const press = (locator) => (touch ? locator.tap({ timeout: T }) : locator.click({ timeout: T }));
    const visible = (p, selector) => p.locator(selector).first().isVisible().catch(() => false);
    const account = (p) => p.evaluate(() => window.__home?.account).catch(() => undefined);
    const atHomeAs = async (p, who) => hostOf(p) === `home.${root}` && !new URL(p.url()).pathname.startsWith("/common/enter") && (await account(p)) === who;
    const text = async (p) => (await p.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");

    let where = "starting";
    const step = async (label, fn) => {
        where = label;
        try {
            const out = await fn();
            passed++;
            console.log(`ok   [${view}] ${label}${out ? " — " + out : ""}`);
        } catch (e) {
            failed++;
            console.log(`FAIL [${view}] ${label} — ${e.message.split("\n")[0]}`);
            for (const p of context.pages()) console.log(`     window at ${p.url().slice(0, 140)}: "${(await text(p)).slice(0, 300)}"`);
            for (const f of page.frames()) {
                const buttons = await f.locator("button:visible, a:visible").evaluateAll((all) => all.slice(0, 24).map((b) => `${b.tagName === "A" ? "a " + (b.getAttribute("href") ?? "") + " " : ""}${b.id ? "#" + b.id : ""}[${[...b.attributes].filter((x) => x.name.startsWith("data-")).map((x) => `${x.name}=${x.value}`).join(" ")}] "${(b.innerText || b.getAttribute("aria-label") || "").trim().slice(0, 30)}"`)).catch(() => []);
                if (buttons.length) console.log(`     frame ${f.url().slice(0, 70)}: ${buttons.join(" | ")}`);
            }
            if (refused.length) console.log(`     the node refused: ${refused.join("; ")}`);
            for (const line of said.filter((l) => !l.startsWith("error: Failed to load resource")).slice(-12)) console.log(`     ${line}`);
            console.log(`     the windows went: ${went.slice(-8).map((u) => u.replace(/^https:\/\//, "").replace(`.${root}`, "").slice(0, 80)).join(" > ")}`);
            throw e;
        }
    };

    /** The wallet in Home's dock, as `who`: its frame, with the row of the first token it lists. */
    const wallet = async (who) => {
        const end = Date.now() + 90000;
        for (;;) {
            const frame = page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(originOf("tokens")));
            const row = frame?.locator('main [data-testid="token-row"]').first();
            if (row && (await row.isVisible().catch(() => false))) {
                check((await account(page)) === who, `the dock is not ${who}'s`);
                return { frame, row };
            }
            // (On one token's own page, where a tap on its row leads: back to the wallet's first screen, by its own link.)
            const back = frame?.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true });
            if (frame && new URL(frame.url()).pathname !== "/" && (await back.isVisible().catch(() => false))) await press(back).catch(() => {});
            if (Date.now() > end) throw new Error(`the wallet did not come up as ${who}: Home says "${(await text(page)).slice(0, 240)}"`);
            await page.waitForTimeout(300);
        }
    };
    const amountOf = async (row) => Number((await row.locator('[data-testid="token-amount"]').innerText()).replace(/,/g, ""));

    const limit = setTimeout(async () => {
        console.log(`FAIL [${view}] THE WALK'S TIME LIMIT (${LIMIT} ms) at: ${where}`);
        for (const p of context.pages()) console.log(`     window at ${p.url().slice(0, 140)}`);
        await browser.close().catch(() => {});
        process.exit(2);
    }, LIMIT);

    try {
        await step(`a new person signs up from Home with a passkey and is in Home as themselves, with nothing more to press`, async () => {
            await page.goto(`${HOME}/`);
            await page.waitForSelector('#welcome [data-do="sign-in"]', { timeout: T });
            await press(page.locator('#welcome [data-do="sign-in"]:visible').first());
            const did = [];
            const end = Date.now() + 120000;
            let started, approved, created, how, named, kept, closing;
            while (!(named && (await atHomeAs(page, A)))) {
                if (Date.now() > end) throw new Error(`the sign-up did not end in Home as ${A} (did: ${did.join(", ") || "nothing"})`);
                const h = hostOf(page);
                const signup = h.startsWith("x-signup.");
                if (!started && !signup && (await visible(page, "#view-welcome:not([hidden]) #start-providers button"))) {
                    await press(page.locator("#start-providers button").first());
                    started = true;
                    did.push("chose a way to sign up");
                } else if (!approved && (await visible(page, "#login"))) {
                    // (The development provider's own page: who the provider says this is.)
                    await page.fill("#login", A);
                    await press(page.locator("#approve"));
                    approved = true;
                } else if (!created && (await visible(page, "#acct-create:not([disabled])"))) {
                    await press(page.locator("#acct-create"));
                    created = true;
                } else if (!how && signup && (await visible(page, "#providers button"))) {
                    await press(page.locator("#providers button").first());
                    how = true;
                } else if (!named && h.startsWith("invite.") && (await visible(page, "form #name:not([disabled])"))) {
                    await page.fill("#name", A);
                    await page.waitForFunction((want) => document.getElementById("name-says")?.textContent?.includes(`${want} is free`), A, { timeout: T });
                    const invite = page;
                    const [vault] = await Promise.all([context.waitForEvent("page", { timeout: T }), press(page.locator('form button[type="submit"]'))]);
                    page = vault;
                    named = true;
                    did.push("named the account on the invitation; its button opened the vault's window");
                    closing = invite;
                } else if (named && h.startsWith("vault.") && (await visible(page, "#act:not([hidden])"))) {
                    // The vault's page asks for the press a passkey needs: the one press of the passkey itself.
                    const words = (await page.locator("#act").innerText()).trim();
                    await press(page.locator("#act"));
                    did.push(`pressed the vault's "${words}"`);
                    await page.waitForTimeout(500);
                } else if (!kept && (await visible(page, "#fb-keep:not([hidden]) #fb-kept"))) {
                    await press(page.locator("#fb-kept"));
                    kept = true;
                    did.push("kept the password the vault showed");
                } else if (named && (await visible(page, `button.si-btn:has-text("Continue as")`))) {
                    throw new Error(`after signing up, the sign-in page asks which account to continue as: the person is not signed in (did: ${did.join(", ")})`);
                } else if (named && h === `supervisor.${root}` && (await visible(page, "#view-welcome:not([hidden]) #start-name"))) {
                    throw new Error(`after signing up, the person is at the sign-in page, asked to log in or create an account (did: ${did.join(", ")})`);
                } else if (named && h.startsWith("vault.") && /Nothing to do here/.test(await text(page))) {
                    throw new Error(`the vault's page says "Nothing to do here": what it needed was not kept by this browser (did: ${did.join(", ")})`);
                } else if (named && /common\/enter|common\/accept-session/.test(page.url()) === false && /"error"\s*:/.test((await text(page)).slice(0, 200))) {
                    throw new Error(`the person is shown the node's refusal: ${(await text(page)).slice(0, 160)}`);
                }
                await page.waitForTimeout(250);
            }
            // The invitation's window says the account is made and that it can be closed: it is closed.
            await closing?.close().catch(() => {});
            const made = device.passkeys();
            check(made.length === 1, `the device has ${made.length} passkeys after the sign-up`);
            check(made[0].rpId === `vault.${name}` || made[0].rpId === name, `the passkey is for ${made[0].rpId}`);
            check(device.asked.every((a) => new URL(a.top).host === `vault.${root}`), `a passkey was asked for under ${device.asked.map((a) => a.top).join(", ")}`);
            return `${A}: ${did.join("; ")}`;
        });

        await step(`the node refused nothing of the sign-in, and Home does not say this browser cannot act as them`, async () => {
            // (Home settles: its host answers who the app is entered as a moment after the page is up.)
            await page.waitForTimeout(4000);
            check(refused.length === 0, `the node refused: ${refused.join("; ")}`);
            const says = await text(page);
            check(!/cannot act as/i.test(says), `Home says: "${says.match(/[^.]*cannot act as[^.]*\./i)?.[0] ?? says.slice(0, 200)}"`);
            check(!(await visible(page, `button:has-text("Sign in here as")`)), `Home offers "Sign in here as ${A}": the person has one more press to make`);
            check((await account(page)) === A, `Home is ${await account(page)}'s`);
            return `Home is ${A}'s`;
        });

        // (STEPS=sign-up: the first two only, for running the sign-up many times over.)
        if (process.env.STEPS === "sign-up") return;
        let had;
        await step(`${A} goes to the wallet: the App Store's page, in Home, adds it AS THEM (a transaction of theirs), and the wallet opens with their own balance`, async () => {
            await page.goto(`${HOME}/@tokens/`);
            // The wallet is not one of a new account's apps: Home shows the App Store's page for it, and its button
            // adds it. That is the App Store, an app in the dock, sending a transaction as the person.
            const end = Date.now() + 60000;
            for (;;) {
                const store = page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(originOf("appstore")));
                const add = store?.locator('[data-testid="add-app"]');
                if (add && (await add.isVisible().catch(() => false))) {
                    await press(add);
                    break;
                }
                if (page.frames().some((f) => f.url().startsWith(originOf("tokens")))) break;
                if (Date.now() > end) throw new Error(`neither the wallet nor the App Store's page for it came up: Home says "${(await text(page)).slice(0, 240)}"`);
                await page.waitForTimeout(300);
            }
            // (Home goes on to the wallet by itself when the chain's news of the new app reaches it, over the host's socket.)
            const { row } = await wallet(A);
            had = await amountOf(row);
            check(Number.isFinite(had) && had >= 1, `the balance reads ${had}: the invitation's gift is not there`);
            return `${had}; Home went on to the wallet by itself`;
        });

        const send = async (memo) => {
            const { frame, row } = await wallet(A);
            const before = await amountOf(row);
            await press(frame.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true }));
            await press(frame.locator('main [data-testid="actions"]').getByRole("link", { name: "Send", exact: true }));
            await frame.fill("#send-to", to);
            await frame.fill("#send-amount", "1");
            await frame.fill("#send-memo", memo);
            await press(frame.locator("main").getByRole("button", { name: "Send", exact: true }));
            await frame.locator("[data-sonner-toast]").filter({ hasText: "Sent" }).first().waitFor({ timeout: T });
            const end = Date.now() + T;
            for (;;) {
                const now = await amountOf((await wallet(A)).row).catch(() => NaN);
                if (now === before - 1) return `${before} -> ${now}`;
                if (Date.now() > end) throw new Error(`the wallet said Sent, and the balance is ${now} (it was ${before})`);
                await page.waitForTimeout(400);
            }
        };
        // Who it is sent to: whoever invited them (an account the chain has, and not one of the walk's making).
        const to = new URL(went.find((u) => u.startsWith(`${HOME}/?`) && u.includes("welcome=")) ?? `${HOME}/?welcome=`).searchParams.get("welcome") || process.env.SEND_TO;
        await step(`${A} sends 1 from the wallet: a transaction the network took, and the balance is one less`, async () => {
            check(to, "nobody to send to: the arrival did not name who invited, and SEND_TO is not set");
            return `to @${to}: ${await send(`safari walk ${rand()}`)}`;
        });

        // THE ACCOUNT'S KEYS RIDE ITS FIRST TRANSACTIONS, OR HOME SAYS THAT THEY DID NOT AND WHY: never neither.
        // (WebKit keeps the vault's store apart under Home's page, so there they are not published today and Home
        // says so; when the vault's frame under Home can make them, the WebKit side of this becomes Chromium's.)
        await step(`after those transactions Home either says nothing (the keys were published) or says they were not, why, and takes the word away when pressed`, async () => {
            const said = () => page.evaluate(() => { const line = document.getElementById("unpublished"); return { shown: !!line && !line.hidden && line.getBoundingClientRect().height > 0, why: line?.dataset.why ?? "", words: line?.innerText ?? "" }; });
            const now = await said();
            if (engineName !== "webkit") {
                check(!now.shown, `Home says the keys were not published (${now.why}): "${now.words}"`);
                return "nothing said";
            }
            check(now.shown, "the keys cannot be published from this browser, and Home says nothing of it");
            check(now.why === "vault-not-here" && now.words.includes("Your keys for apps are not published yet."), `Home says "${now.words}" (${now.why})`);
            await press(page.locator('#unpublished [data-do="unpublished-ok"]'));
            check(!(await said()).shown, "the word stays after OK");
            return `"${now.words.replace(/\s+/g, " ").slice(0, 120)}"; gone after OK`;
        });

        await step(`${A} signs out in Home, and signs in again: back in Home as ${A}, and a passkey is asked for nowhere but at the vault's page`, async () => {
            await page.goto(`${HOME}/`);
            await press(page.locator("#me"));
            await page.waitForSelector("#panel-me.open", { timeout: T });
            await press(page.locator('#panel-me.open [data-do="sign-out"]:visible').first());
            let end = Date.now() + 60000;
            while (!(hostOf(page) === `home.${root}` && (await page.evaluate(() => window.__home && window.__home.account === null).catch(() => false)))) {
                if (Date.now() > end) throw new Error(`signing out did not end in Home as nobody: ${page.url().slice(0, 120)}`);
                if (await visible(page, "#leave-go")) await press(page.locator("#leave-go")).catch(() => {});
                await page.waitForTimeout(300);
            }
            const before = device.asked.length;
            await press(page.locator('#welcome [data-do="sign-in"]:visible').first());
            end = Date.now() + 90000;
            const did = [];
            let typed = false;
            let continued = 0;
            while (!(await atHomeAs(page, A))) {
                if (Date.now() > end) throw new Error(`the sign-in did not end in Home as ${A} (did: ${did.join(", ") || "nothing"}); the node refused: ${refused.join("; ") || "nothing"}`);
                const go = page.locator("button.si-btn", { hasText: `Continue as ${A}` });
                if (continued < 2 && (await go.isVisible().catch(() => false))) {
                    await press(go).catch(() => {});
                    continued++;
                    did.push(`pressed "Continue as ${A}"`);
                    await page.waitForTimeout(600);
                } else if (!typed && (await visible(page, "#view-welcome:not([hidden]) #start-name"))) {
                    await page.fill("#start-name", A);
                    await press(page.locator("#btn-create"));
                    typed = true;
                    did.push("typed the name");
                } else if (hostOf(page).startsWith("vault.") && (await visible(page, "#act:not([hidden])"))) {
                    await press(page.locator("#act")).catch(() => {});
                    did.push("pressed the vault's button");
                    await page.waitForTimeout(500);
                }
                await page.waitForTimeout(300);
            }
            const asks = device.asked.slice(before);
            // (Whether the passkey is asked again is the vault's to say: where this browser's vault still holds the
            // account's key, the person only says who they continue as. Which of the two happened is reported.)
            check(asks.every((a) => new URL(a.top).host === `vault.${root}` && new URL(a.origin).host === `vault.${root}`), `the passkey was asked for at ${asks.map((a) => `${a.origin} under ${a.top}`).join(", ")}`);
            check(refused.length === 0, `the node refused: ${refused.join("; ")}`);
            await page.waitForTimeout(3000);
            check(!/cannot act as/i.test(await text(page)), "Home says this browser cannot act as them");
            return `${did.join(", ")}; ${asks.some((a) => a.op === "get" && a.ok) ? "the passkey was presented at the vault's page" : "the vault still held the key: no passkey was asked"}`;
        });

        await step(`from that new session the wallet is ${A}'s again, and a second Send is taken`, async () => {
            await page.goto(`${HOME}/@tokens/`);
            const now = await amountOf((await wallet(A)).row);
            check(now === had - 1, `the balance reads ${now}; it was ${had - 1} before signing out`);
            return await send(`safari walk again ${rand()}`);
        });
    } catch {
        // (Said by the step that failed.)
    } finally {
        clearTimeout(limit);
        await context.close().catch(() => {});
    }
};

console.log(`the Safari walk on ${root} in ${engineName} ${browser.version()}; the passkey is a software stand-in (soft-passkey.mjs), not a browser's`);
for (const view of views) {
    check(VIEWS[view], `no view "${view}": wide or phone`);
    await walk(view);
}
console.log(`\n${passed} passed, ${failed} failed`);
await browser.close();
process.exit(failed ? 1 : 0);
