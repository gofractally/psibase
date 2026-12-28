// THE SAFARI WALK: a new person, in WebKit, signs up with a passkey and is in Home as themselves with nothing more
// to press; opens the wallet from Home and it acts as them; sends a transaction; signs out and in again by passkey;
// and the wallet is theirs again. Twice: on a wide window, and on a phone's (390x844, touch, every press a tap).
//
//   PSIBASE_HOST=<the network's name> node safari-walk.mjs <port>
//     ENGINE=webkit|chromium   (webkit)   the same walk in Chromium says a failure is the pages', not WebKit's
//     VIEWS=wide,phone         (both)
//     STEPS=sign-up            (all)      only the sign-up and what Home says after it
//     HASHED_USER=1            (off)      the person's name is one that is stored HASHED (Tokens ui/e2e/names.mjs);
//                                         else it is a readable one. Never left to chance: see THE PERSON'S NAME.
//     INVITE_LINKS=<link>[,<link>] INVITE_MAKER=<account>   (none)   A PERSON'S INVITE, taken by a second new person:
//                                         open invites that account made in the Invite app, one for each view (an
//                                         invite is used once). With none, that step is said NOT RUN.
//     MAKE_INVITE=1            (off)      the walk's own first person makes the invites, in the Invite app (a chain
//                                         whose package set has it): the step above, and the same once more in a
//                                         browser that kept the records of ANOTHER network at this address.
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
//      had just signed up should not have to: no "Continue as", no press at a note of Home's, no name typed twice.
//   2. the node refused nothing on the way (no 4xx to the two posts a sign-in ends with), and Home does not hold
//      up its note for an account this browser cannot act as. THAT NOTE IS KNOWN BY ITS OWN ELEMENT (`noteUp`: the
//      dock's note with a press that carries `data-continue`), never by its words, which are Home's to change.
//   3. going to the wallet: it opens with their balance (a read the network answers only to them). Where it is not
//      one of a new account's apps, Home's line says so, and they add it by its name under "Add an app" (their
//      first transaction) and open it by its icon.
//      THE ACCOUNT'S KEYS RIDE ITS FIRST TRANSACTION (that add; the Send of 4 where the wallet is one of a
//      new account's apps and nothing is added): the chain's directory then has the account's key roots and its
//      first-contact key, where it had neither when they arrived; and Home says nothing of keys not published. In
//      WebKit too (the vault's frame under Home makes them from the dock's grant).
//   4. a Send from the wallet: one transaction, taken; the balance is one less.
//   1b. THE INVITATION the node's own sign-up goes through is A HOST'S: its page said a welcome gift from the host,
//      by the host's name, named no account and spoke of no favor; and Home's welcome after it is Profile's page
//      alone, naming nobody (no Contacts step, no Favor step).
//   6. (INVITE_LINKS) A PERSON'S INVITE: its page names who invites and the favor that comes of it; the person who
//      takes it is in Home as themselves, and the welcome is Profile's page alone here too, naming nobody.
//      A sign-up that STARTS AT THE INVITE'S LINK never passed a page of Home before the account was made: the
//      person presses nothing after making the passkey, the passkey is asked for once, and the only thing the node
//      is asked that it has not got is whether a request of Home's waits (one 404, the question itself).
//   5. signing out ends in Home as nobody; signing in again ends in Home as the person (a passkey, where the vault
//      asks for one, is asked AT THE VAULT'S PAGE and nowhere else); the wallet shows the balance again and a
//      second Send is taken.
import { createRequire } from "node:module";
import fs from "node:fs";
import path from "node:path";
import tls from "node:tls";
import { createHash } from "node:crypto";
import { accountNumber, accountNumberFromString } from "../../../../shared-ui/lib/account-codec.ts";
import { hashedName, kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";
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
/** Open invites a person made, one for each view, and that person's account. */
const LINKS = (process.env.INVITE_LINKS ?? "").split(",").filter(Boolean);
const MAKER = process.env.INVITE_MAKER ?? "";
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
    let context = await browser.newContext({ ...VIEWS[view], ignoreHTTPSErrors: engineName === "webkit" });
    const device = await softPasskeys(context, { prf: true, needsPress: true });
    await firstContact(context);
    // THE PERSON'S NAME IS OF A KIND CHOSEN ON PURPOSE (gofractally/psibase#2608): a readable one, or, with
    // HASHED_USER=1, one that is stored hashed. In a token's `sub` the node writes a hashed account as `#` and thirteen
    // letters (its number), never as its name; the directory of keys answers with the name. Drawn at random, as `s`,
    // six letters and `wd`, 58 names in 100 are hashed, and a run would differ from the next by that alone.
    const A = (process.env.HASHED_USER === "1" ? hashedName : readableName)(view === "phone" ? "sp" : "sw");
    /** Whether `text`, an account as the node writes it (its name, or its number as `#` and letters), is the person: by the account's NUMBER, never by its spelling. */
    const isA = (text) => typeof text === "string" && accountNumberFromString(text) === accountNumber(A);
    /** What the node refused, of what a sign-in ends with; and every page's console errors, for a failure's report. */
    const refused = [];
    const said = [];
    const went = [];
    /** The account's token, for asking the chain what only a signed-in reader is told: taken in the wallet's step, from the one request made for it there. */
    let token;
    /** The person's token on a request, where it carries one. */
    const tokenOn = async (r) => {
        const a = (await r.allHeaders().catch(() => r.headers()))["authorization"];
        if (!a?.startsWith("Bearer ")) return undefined;
        try {
            return isA(JSON.parse(Buffer.from(a.slice(7).split(".")[1], "base64url").toString()).sub) ? a.slice(7) : undefined;
        } catch {
            return undefined; // (not a token of an account)
        }
    };
    /** What the chain's directory of keys says of the account: its key roots, and its first-contact key (`publishAccount`). */
    const published = async () => {
        // (Asked by the walk itself with the account's token: the directory answers a signed-in reader only. The
        // certificate is the scratch chain's own.)
        const asker = await pw.request.newContext({ ignoreHTTPSErrors: true });
        const r = await asker.post(`${originOf("key-roots")}/graphql`, {
            headers: { "Content-Type": "application/graphql", Authorization: `Bearer ${token}` },
            data: `query { roots(account: ${JSON.stringify(A)}) { account state } account(account: ${JSON.stringify(A)}) { account state } }`,
        });
        const body = await r.text();
        await asker.dispose();
        let data;
        try {
            data = JSON.parse(body).data;
        } catch {
            /* said below */
        }
        if (!isA(data?.roots?.account) || !isA(data?.account?.account)) throw new Error(`the directory of keys answered ${r.status()}: ${body.slice(0, 300)}`);
        return { roots: data.roots.state, account: data.account.state };
    };
    const hear = (context) => context.on("page", (page) => {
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
    hear(context);
    let page = await context.newPage();
    /** A press as this view's person makes it: a tap on a phone, a click with a mouse. Never a hover. */
    const press = (locator) => (touch ? locator.tap({ timeout: T }) : locator.click({ timeout: T }));
    const visible = (p, selector) => p.locator(selector).first().isVisible().catch(() => false);
    const account = (p) => p.evaluate(() => window.__home?.account).catch(() => undefined);
    const atHomeAs = async (p, who) => hostOf(p) === `home.${root}` && !new URL(p.url()).pathname.startsWith("/common/enter") && (await account(p)) === who;
    const text = async (p) => (await p.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
    /**
     * Home's note for an account this browser cannot act as, where it is up: what it reads ("": it is not up). Known
     * by its element, the dock's note holding a press that carries `data-continue`. (Each of the two checks on it was
     * held against a Home built to take this device to hold nobody at that moment: the check fails and says what the
     * note reads.)
     */
    const noteUp = async (p) => ((await visible(p, "#note:not([hidden]) [data-continue]")) ? (await p.locator("#note").innerText().catch(() => "")).replace(/\s+/g, " ").trim() || "(a note with no words)" : "");

    /** Home's welcome, as its dock says it (`window.__home.welcome`), waited for `ms`; undefined when there is none. */
    const welcomeOf = async (p, ms = 20000) => {
        if (ms) await p.waitForFunction(() => !!window.__home?.welcome?.step && window.__home.frames.length > 0, null, { timeout: ms }).catch(() => undefined);
        return (await p.evaluate(() => JSON.parse(JSON.stringify(window.__home?.welcome ?? null))).catch(() => null)) ?? undefined;
    };
    /** The welcome's page of `app`, in front in Home's dock: its words (once it names `names`), and then its "Not now". */
    const notNow = async (app, names) => {
        await page.waitForFunction((a) => window.__home.welcome?.step?.app === a && window.__home.active === a, app, { timeout: T });
        let frame;
        for (const end = Date.now() + T; !(frame = page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(originOf(app)))); ) {
            check(Date.now() < end, `the welcome stands at ${app} and no frame of it is there`);
            await page.waitForTimeout(100);
        }
        await frame.locator("#skip").waitFor({ timeout: T });
        if (names) await frame.waitForFunction((who) => document.body.innerText.includes(who), names, { timeout: 20000 }).catch(() => undefined);
        const words = (await frame.locator("body").innerText()).replace(/\s+/g, " ").trim();
        await press(frame.locator("#skip"));
        await page.waitForFunction((a) => window.__home.welcome?.step?.app !== a, app, { timeout: T });
        return words;
    };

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

    /**
     * FROM WHEREVER `page` STANDS (the sign-in page of a sign-up, or an invitation's own page) TO HOME AS `who`: every
     * press a new person makes on the way, and no other. What was done, and what the invitation's page said.
     */
    const through = async (who) => {
        const did = [];
        const end = Date.now() + 120000;
        let started, approved, created, how, named, kept, closing, invitation, pressedAt;
        while (!(named && (await atHomeAs(page, who)))) {
            if (Date.now() > end) throw new Error(`the sign-up did not end in Home as ${who} (did: ${did.join(", ") || "nothing"})`);
            const h = hostOf(page);
            const signup = h.startsWith("x-signup.");
            if (!started && !signup && (await visible(page, "#view-welcome:not([hidden]) #start-providers button"))) {
                await press(page.locator("#start-providers button").first());
                started = true;
                did.push("chose a way to sign up");
                pressedAt = Date.now();
            } else if (!approved && (await visible(page, "#login"))) {
                // (The development provider's own page: who the provider says this is.)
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
                // (What the invitation's page says before it is answered, and its tab's title: held by the steps after.)
            invitation = { title: await page.title(), words: (await page.locator("#invite").innerText()).replace(/\s+/g, " ").trim() };
            await page.fill("#handle", who);
                await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), who, { timeout: T });
                const invite = page;
                const [vault] = await Promise.all([context.waitForEvent("page", { timeout: T }), press(page.locator('form button[type="submit"]'))]);
                page = vault;
                named = true;
                did.push("named the account on the invitation; its button opened the vault's window");
                pressedAt = Date.now();
                closing = invite;
            } else if (named && h.startsWith("vault.") && (await visible(page, "#act:not([hidden])"))) {
                // The vault's page asks for the press a passkey needs: the one press of the passkey itself.
                const words = (await page.locator("#act").innerText()).trim();
                await press(page.locator("#act"));
                did.push(`pressed the vault's "${words}"`);
                pressedAt = Date.now();
                await page.waitForTimeout(500);
            } else if (!kept && (await visible(page, "#fb-keep:not([hidden]) #fb-kept"))) {
                await press(page.locator("#fb-kept"));
                kept = true;
                did.push("kept the password the vault showed");
                pressedAt = Date.now();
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
        // (`took`: from the person's last press to Home as them; where that press made the passkey, its making and the account's are in it.)
        return { did, invitation, took: Date.now() - pressedAt };
    };
    /** What the invitation's page of the first sign-up said. */
    let invitation;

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
            const came = await through(A);
            invitation = came.invitation;
            const did = came.did;
            const made = device.passkeys();
            check(made.length === 1, `the device has ${made.length} passkeys after the sign-up`);
            check(made[0].rpId === `vault.${name}` || made[0].rpId === name, `the passkey is for ${made[0].rpId}`);
            check(device.asked.every((a) => new URL(a.top).host === `vault.${root}`), `a passkey was asked for under ${device.asked.map((a) => a.top).join(", ")}`);
            return `${kindOf(A)}: ${did.join("; ")}; in Home ${(came.took / 1000).toFixed(1)} s after their last press`;
        });

        await step(`the node refused nothing of the sign-in, and Home holds up no note that this browser cannot act as them`, async () => {
            // (Home settles: its host answers who the app is entered as a moment after the page is up.)
            await page.waitForTimeout(4000);
            check(refused.length === 0, `the node refused: ${refused.join("; ")}`);
            const note = await noteUp(page);
            check(!note, `Home holds up its note, and the person has one more press to make: "${note.slice(0, 200)}"`);
            check((await account(page)) === A, `Home is ${await account(page)}'s`);
            return `Home is ${A}'s`;
        });

        await step(`the invitation was THE HOST'S: its page said a welcome gift from ${name}, named no account and spoke of no favor; and Home's welcome is Profile's page alone`, async () => {
            check(invitation, "the sign-up passed no invitation's page");
            // (The one "@" on the page stands before the box the person types their own name in: it is no account's.)
            check(!/@[a-z0-9]/i.test(invitation.words) && !invitation.title.includes("@"), `the invitation's page names an account: "${invitation.words.slice(0, 200)}" (its title: "${invitation.title}")`);
            check(!/favor/i.test(invitation.words + invitation.title), `the invitation's page speaks of a favor: "${invitation.words.slice(0, 300)}"`);
            const gives = new RegExp(`A welcome gift from ${name.replace(/\./g, "\\.")}: [\\d.]+ psi, and [\\d.]+ psi of fuel to get started\\.`).exec(invitation.words);
            check(gives, `the invitation's page does not say what the host gives, by the host's name: "${invitation.words.slice(0, 300)}"`);
            const welcome = await welcomeOf(page);
            check(welcome?.step?.app === "profiles" && !("inviter" in welcome) && !("invite" in welcome) && welcome.at === 0, `Home's welcome after a host's sign-up: ${JSON.stringify(welcome)}`);
            // "Not now" on Profile's page: the welcome is over, with no page of Contacts or of Favor after it.
            await notNow("profiles");
            await page.waitForTimeout(2500);
            const after = await welcomeOf(page, 0);
            check(!after && !page.frames().some((f) => ["contacts", "favor"].some((app) => f.url().startsWith(originOf(app)))), `after Profile's page the welcome goes on: ${JSON.stringify(after)}`);
            return `"${gives[0]}"; the welcome: Profile's page, and no other`;
        });

        // (STEPS=sign-up: the first two only, for running the sign-up many times over.)
        if (process.env.STEPS === "sign-up") return;
        let had;
        /**
         * THE ACCOUNT'S KEYS RIDE ITS FIRST TRANSACTION: once that one is taken the chain has the account's key roots
         * (key-roots `set`) and its first-contact key (`publishAccount`), and had neither when they arrived. In
         * WebKit too, where the vault's frame under Home makes them from the dock's grant. Which transaction is the
         * first depends on the network: the add of the wallet to their Home where it is not one of a new account's
         * apps, the wallet's Send where it is. (WHAT THIS DOES NOT READ: a transaction's own list of actions. The chain
         * serves no block's body, and the host's pushes are a shared worker's, which the walk does not see. That
         * they are appended to the person's transaction, and never sent as one of their own, is held by
         * Supervisor's publications tests.)
         */
        let firstTaken = false;
        const keysRode = async (which) => {
            const after = await published();
            const why = await page.evaluate(() => document.getElementById("unpublished")?.dataset.why ?? "").catch(() => "");
            check(after.roots === "roots" && after.account === "first-contact", `after ${A}'s first transaction (${which}) the chain's directory of keys says ${JSON.stringify(after)}${why ? `; Home was told "${why}"` : ""}`);
            firstTaken = true;
            return `their first transaction (${which}) published the account's key roots and its first-contact key`;
        };
        await step(`${A} goes to the wallet: it opens with their own balance (where it is not one of their apps yet, Home's line says so and they add it by its name under "Add an app": NOT RUN (written by reading))`, async () => {
            await page.goto(`${HOME}/@tokens/`);
            // Where the wallet is not one of a new account's apps, Home frames nothing and its line says how it is
            // added: its name typed under "Add an app", and "Add". That is one transaction of the person's own (the
            // write of their list). BEFORE IT the chain has none of the account's keys.
            // THE ACCOUNT'S TOKEN, for the walk's own question to the chain's directory of keys. No request of a page
            // carries it until Home's account panel is opened: the supervisor's frame under Home then reads the
            // account's published keys from that directory, with the token (a read: nothing is pushed). The panel is
            // opened as a person opens it, and THAT request is waited for, by a wait armed before the press.
            const [asked] = await Promise.all([
                page.waitForRequest(async (r) => new URL(r.url()).host === `key-roots.${root}` && !!(await tokenOn(r)), { timeout: T }).catch(() => {
                    throw new Error(`Home's account panel was opened, and in ${T / 1000} s no request to the chain's directory of keys carried ${A}'s token: the directory cannot be asked`);
                }),
                press(page.locator("#me")),
            ]);
            token = await tokenOn(asked);
            await page.keyboard.press("Escape");
            await page.waitForFunction(() => window.__home.panel === null, null, { timeout: T });
            const before = await published();
            check(before.roots === "no-roots" && before.account !== "first-contact", `before its first transaction the chain already has keys of ${A}: ${JSON.stringify(before)}`);
            const end = Date.now() + 60000;
            let added = false;
            let opened = false;
            for (;;) {
                if (page.frames().some((f) => f.url().startsWith(originOf("tokens")))) break;
                if (!added && (await page.locator("#stray").isVisible().catch(() => false))) {
                    // (Typed once: a name typed again while the first is looked for ends that asking.)
                    await press(page.locator("#add-app:not([hidden]) #add-app-field"));
                    await page.keyboard.type("tokens", { delay: 10 });
                    await press(page.locator("#add-app-go"));
                    added = true;
                }
                // (Added, nothing is opened by itself: the person opens the wallet by its icon on their Home, once.)
                const icon = page.locator('#track .slot[data-key="tokens"] .launch');
                if (added && !opened && (await icon.isVisible().catch(() => false))) {
                    await press(icon);
                    opened = true;
                }
                if (Date.now() > end) throw new Error(`neither the wallet nor Home's line about it came up: Home says "${(await text(page)).slice(0, 240)}"`);
                await page.waitForTimeout(300);
            }
            const { row } = await wallet(A);
            had = await amountOf(row);
            check(Number.isFinite(had) && had >= 1, `the balance reads ${had}: the invitation's gift is not there`);
            if (!added) return `${had}; the wallet is one of a new account's apps on this network: nothing was added, and no transaction was made`;
            return `${had}; they added the wallet by its name and opened it by its icon; ${await keysRode("the add of the wallet to their Home")}`;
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
            const sent = await send(`safari walk ${rand()}`);
            return `to @${to}: ${sent}${firstTaken ? "" : `; ${await keysRode("the wallet's Send")}`}`;
        });

        // THE ACCOUNT'S KEYS RODE ITS FIRST TRANSACTION (`keysRode`), SO HOME SAYS NOTHING OF KEYS THAT WERE NOT PUBLISHED.
        await step(`after those transactions Home says nothing of keys that were not published`, async () => {
            const now = await page.evaluate(() => { const line = document.getElementById("unpublished"); return { shown: !!line && !line.hidden && line.getBoundingClientRect().height > 0, why: line?.dataset.why ?? "", words: line?.innerText ?? "" }; });
            check(!now.shown, `Home says the keys were not published (${now.why}): "${now.words}"`);
            return "nothing said";
        });

        await step(`${A} signs out in Home, and signs in again: back in Home as ${A}, and a passkey is asked for nowhere but at the vault's page`, async () => {
            await page.goto(`${HOME}/`);
            await press(page.locator("#me"));
            await page.waitForSelector("#panel-me.open", { timeout: T });
            // WHAT THE VAULT KEEPS UNDER HOME'S PAGE FOR THE ACCOUNT (looked at from inside the vault's own frames
            // there): the grants placed for it. In a browser that keeps the vault's storage apart under Home (WebKit)
            // that is the dock's grant, which carries the account's vault secret; signing out must delete it.
            // (Through a frame of the vault's that the walk itself puts under Home's page, as Home puts the vault's
            // entering frame there: it is in the same storage as every frame of the vault under this page, and it is
            // there whether or not anybody is signed in.)
            const grantsKept = async () => {
                const name = `walk-vault-${rand()}`;
                await page.evaluate(
                    ({ src, name }) =>
                        new Promise((res, rej) => {
                            const frame = document.createElement("iframe");
                            frame.name = name;
                            frame.hidden = true;
                            frame.onload = () => res();
                            frame.onerror = () => rej(new Error("the vault's frame did not load"));
                            frame.src = src;
                            document.body.append(frame);
                        }),
                    { src: `${originOf("vault")}/enter.html`, name },
                );
                const frame = page.frames().find((f) => f.name() === name);
                check(frame && frame.url().startsWith(originOf("vault")), "the vault's frame could not be put under Home's page to look through");
                const rows = await frame.evaluate(async (account) => {
                    let n = 0;
                    for (const d of await indexedDB.databases()) {
                        const db = await new Promise((res, rej) => { const r = indexedDB.open(d.name); r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error); });
                        for (const store of db.objectStoreNames) {
                            const keys = await new Promise((res) => { const r = db.transaction(store).objectStore(store).getAllKeys(); r.onsuccess = () => res(r.result); });
                            n += keys.filter((k) => typeof k === "string" && k.startsWith("grant:") && k.endsWith(`:${account}`)).length;
                        }
                        db.close();
                    }
                    return n;
                }, A);
                await page.evaluate((name) => document.querySelector(`iframe[name="${name}"]`)?.remove(), name);
                return { rows };
            };
            const keptBefore = await grantsKept();
            if (engineName === "webkit") check(keptBefore.rows > 0, `nothing of ${A} was found kept by the vault under Home before signing out (${JSON.stringify(keptBefore)}): what signing out deletes cannot be seen`);
            await press(page.locator('#panel-me.open [data-do="sign-out"]:visible').first());
            let end = Date.now() + 60000;
            while (!(hostOf(page) === `home.${root}` && (await page.evaluate(() => window.__home && window.__home.account === null).catch(() => false)))) {
                if (Date.now() > end) throw new Error(`signing out did not end in Home as nobody: ${page.url().slice(0, 120)}`);
                if (await visible(page, "#leave-go")) await press(page.locator("#leave-go")).catch(() => {});
                await page.waitForTimeout(300);
            }
            // (The account was signed out on the sign-in page, another top-level page: what the vault keeps under
            // Home's goes when a frame of the vault's next starts under Home, which it has by now or does in a moment.)
            let keptAfter = await grantsKept();
            for (const until = Date.now() + 15000; keptAfter.rows > 0 && Date.now() < until; keptAfter = await grantsKept()) await page.waitForTimeout(500);
            check(keptAfter.rows === 0, `signed out, and the vault under Home still keeps ${keptAfter.rows} grant(s) of ${A}`);
            const keptSaid = `the vault under Home kept ${keptBefore.rows} grant(s) of theirs and keeps ${keptAfter.rows} after signing out`;
            const before = device.asked.length;
            await press(page.locator('#welcome [data-do="sign-in"]:visible').first());
            end = Date.now() + 90000;
            const did = [];
            let typed = false;
            let continued = 0;
            while (!(await atHomeAs(page, A))) {
                if (Date.now() > end) throw new Error(`the sign-in did not end in Home as ${A} (did: ${did.join(", ") || "nothing"}); the node refused: ${refused.join("; ") || "nothing"}`);
                // (The account signed out of Home: it is still listed, and its row is "Log in as", the passkey's.)
                const go = page.locator("button.si-btn", { hasText: `Log in as ${A}` });
                if (continued < 2 && (await go.isVisible().catch(() => false))) {
                    await press(go).catch(() => {});
                    continued++;
                    did.push(`pressed "Log in as ${A}"`);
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
            // (Home's "Sign out" made the vault forget the account's key in this browser: the passkey is what gets back in.)
            check(asks.some((a) => a.op === "get" && a.ok), `signed in again as ${A} and the passkey was not presented (did: ${did.join(", ")})`);
            check(asks.every((a) => new URL(a.top).host === `vault.${root}` && new URL(a.origin).host === `vault.${root}`), `the passkey was asked for at ${asks.map((a) => `${a.origin} under ${a.top}`).join(", ")}`);
            check(refused.length === 0, `the node refused: ${refused.join("; ")}`);
            await page.waitForTimeout(3000);
            const note = await noteUp(page);
            check(!note, `Home holds up its note that this browser cannot act as them: "${note.slice(0, 200)}"`);
            return `${keptSaid}; ${did.join(", ")}; the passkey was presented at the vault's page`;
        });

        await step(`from that new session the wallet is ${A}'s again, and a second Send is taken`, async () => {
            await page.goto(`${HOME}/@tokens/`);
            const now = await amountOf((await wallet(A)).row);
            check(now === had - 1, `the balance reads ${now}; it was ${had - 1} before signing out`);
            return await send(`safari walk again ${rand()}`);
        });

        // A LINK TO AN ACCOUNT THAT IS NOT ON THE PERSON'S HOME (their own account's site).
        await step(`a link to @${A}, which is not on their Home: Home says so in one plain line, with how it is added, NO press and no link, and frames nothing of it (NOT RUN (written by reading))`, async () => {
            const host = `${A}.${root}`;
            await page.goto(`${HOME}/@${A}/some/page?x=1`);
            const line = page.locator("#stray");
            await line.waitFor({ state: "visible", timeout: 60000 });
            const words = (await page.locator("#lead").innerText()).replace(/\s+/g, " ").trim();
            check(words === `@${A} is not on your Home. To add it, type ${A} under "Add an app".`, `Home says: "${words}"`);
            const drawn = await page.evaluate((host) => ({
                links: [...document.querySelectorAll("a[href]")].filter((a) => { try { return new URL(a.href).host === host; } catch { return false; } }).map((a) => a.outerHTML.slice(0, 160)),
                presses: [...document.querySelectorAll("#lead a, #lead button")].map((b) => ({ id: b.id, says: b.textContent.trim() })),
            }), host);
            check(drawn.presses.length === 0, `the line has a press: ${JSON.stringify(drawn.presses)}`);
            check(drawn.links.length === 0, `Home draws ${drawn.links.length} links to ${host}: ${drawn.links.join(" ")}`);
            check(page.frames().every((f) => f === page.mainFrame() || !f.url().startsWith(`https://${host}`)), `a frame of Home's page is at ${host}`);
            check((await account(page)) === A && hostOf(page) === `home.${root}`, `the tab is at ${page.url().slice(0, 120)}`);
            return `"${words}"`;
        });

        // A PERSON'S INVITE, taken by a second new person (their own browser profile and their own passkey device).
        /** The walk's first person makes an invite in the Invite app (Home's dock; the wallet asks them for what it gives). Its link. */
        const makeInvite = async () => {
            await page.goto(`${HOME}/@invite/`);
            let frame;
            let typed = false;
            let opened = false;
            for (const end = Date.now() + 60000; !(frame = page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(originOf("invite")))); ) {
                // (Not on their Home, where Home's line says so: its name typed under "Add an app", once, and "Add";
                // then its icon on their Home, once. Nothing is opened by itself.)
                if (!typed && (await page.locator("#stray").isVisible().catch(() => false))) {
                    typed = true;
                    await press(page.locator("#add-app:not([hidden]) #add-app-field"));
                    await page.keyboard.type("invite", { delay: 10 });
                    await press(page.locator("#add-app-go"));
                }
                const icon = page.locator('#track .slot[data-key="invite"] .launch');
                if (typed && !opened && (await icon.isVisible().catch(() => false))) {
                    opened = true;
                    await press(icon);
                }
                check(Date.now() < end, `the Invite app did not come up in Home: "${(await text(page)).slice(0, 200)}"`);
                await page.waitForTimeout(400);
            }
            await frame.locator("#create-invite").waitFor({ timeout: T });
            await frame.waitForFunction(() => !/Reading/.test(document.getElementById("list")?.innerText ?? "Reading"), null, { timeout: T });
            await frame.locator("#ready").evaluate((e) => (e.hidden = true)).catch(() => {});
            await frame.locator("#fuel").fill("10");
            await frame.locator("#gift").fill("1");
            await press(frame.locator("#create-invite"));
            await page.waitForSelector("#ask:not([hidden])", { timeout: T });
            await page.waitForSelector("#ask:not(.hold)", { timeout: T });
            const asked = page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(originOf("tokens")) && new URL(f.url()).pathname === "/approve.html");
            check(asked, "the wallet did not ask for the invite's fuel and gift");
            await press(asked.getByTestId("approve-yes"));
            await frame.locator("#ready:not([hidden]) #link").waitFor({ timeout: T });
            return (await frame.locator("#link").innerText()).trim();
        };
        /**
         * A second new person takes `link`, the invite of `maker`. `stale`: in a browser that kept, for this address,
         * the sign-in records of ANOTHER network (a chain that was started again at the same name): those are forgotten
         * and the new account is not.
         */
        const takes = async (link, maker, stale) => {
            const B = `t${rand()}${view === "phone" ? "ph" : "wd"}`;
            // (The second person's windows are the walk's from here on: a failure is reported with theirs.)
            const first = [context, page];
            context = await browser.newContext({ ...VIEWS[view], ignoreHTTPSErrors: engineName === "webkit" });
            const deviceB = await softPasskeys(context, { prf: true, needsPress: true });
            await firstContact(context);
            hear(context);
            // (Whether Home's dock ever held its apps back in this person's browser, on any page of it: said by the
            // dock's own mark of that state, as it is set and not by words. The document itself is watched: when this
            // runs it has no element yet.)
            let heldBack = 0;
            await context.exposeBinding("__walkHeldBack", () => void (heldBack += 1));
            await context.addInitScript(() => {
                if (window.top !== window) return;
                new MutationObserver(() => {
                    if (document.body?.dataset.device === "apart") window.__walkHeldBack?.();
                }).observe(document, { attributes: true, subtree: true, attributeFilter: ["data-device"] });
            });
            if (stale)
                await context.addInitScript(() => {
                    if (!location.host.startsWith("supervisor.") || localStorage.getItem("walk.stale")) return;
                    localStorage.setItem("walk.stale", "1");
                    localStorage.setItem("psibase.network.v1", "ee".repeat(32));
                    localStorage.setItem("psibase.accounts.v1", JSON.stringify({ accounts: [{ name: "gone", ownerSeq: "0", activeSeq: "0", held: true }], apps: { home: "gone" }, current: "gone" }));
                });
            page = await context.newPage();
            const heard = said.length;
            const wentFrom = went.length;
            try {
                await step(
                    `A PERSON'S INVITE (made by ${maker})${stale ? ", IN A BROWSER THAT KEPT ANOTHER NETWORK'S RECORDS" : ""}: its page names @${maker} and "Favor from @${maker}"; a second new person takes it with a passkey, is in Home as themselves with nothing more to press and no second use of the passkey, and the welcome is Profile's page alone, naming nobody`,
                    async () => {
                        await page.goto(/^https?:/.test(link) ? link : `https://${link}`);
                        const { invitation: words, did, took } = await through(B);
                        check(words, "the link did not lead to an invitation's page");
                        check(words.words.startsWith(`@${maker} has invited you to `) && words.title.includes(`@${maker}`), `the page of ${maker}'s invite says: "${words.words.slice(0, 200)}" (its title: "${words.title}")`);
                        check(words.words.includes(`Favor from @${maker}`) && !/A welcome gift from/.test(words.words), `the page of ${maker}'s invite lists: "${words.words.slice(0, 400)}"`);
                        // NOTHING MORE TO PRESS, AND THE PASSKEY ONCE: the account's name, the button that opens the vault's
                        // window, and the vault's one button there (which it does not show where the press that opened its
                        // window still counts as the person's). Home asks for no sign-in "here".
                        check(did.filter((d) => d.startsWith("pressed the vault's")).length <= 1 && did.length <= 3, `on the way from the invite to Home the person: ${did.join(", ")}`);
                        check(!deviceB.asked.some((a) => a.op === "get"), `the passkey was asked for again after it was made: ${deviceB.asked.map((a) => `${a.op} at ${new URL(a.top).host}`).join(", ")}`);
                        check(!(await visible(page, "[data-continue]")), `Home offers "${(await page.locator("[data-continue]").first().innerText().catch(() => "")).trim()}": this browser cannot act as ${B} there`);
                        const welcome = await welcomeOf(page);
                        check(welcome && !("inviter" in welcome) && !("invite" in welcome) && welcome.at === 0 && welcome.step?.app === "profiles", `Home's welcome after ${maker}'s invite: ${JSON.stringify(welcome)}; Home is at ${page.url().slice(0, 120)}`);
                        // "Not now" on Profile's page: the welcome is over, with no page of Contacts or of Favor after it.
                        await notNow("profiles");
                        await page.waitForTimeout(1500);
                        const after = await welcomeOf(page, 0);
                        check(!after && !page.frames().some((f) => ["contacts", "favor"].some((app) => f.url().startsWith(originOf(app)))), `after Profile's page the welcome goes on: ${JSON.stringify(after)}`);
                        // WHAT THE NODE WAS ASKED THAT IT HAD NOT GOT, of what the vault's documents hand each other: only
                        // whether a request of Home's waited (none does: no page of Home was passed before the account).
                        const empty = said.slice(heard).filter((line) => /^404 POST vault\/common\/transit\//.test(line));
                        check(empty.every((line) => line === "404 POST vault/common/transit/otk/home/peek") && empty.length <= 1, `the vault asked the node for what could not be there: ${empty.join(", ")}`);
                        // HOME MADE NO ROUND BY ITSELF ON THE WAY IN (gofractally/psibase#3208). The supervisor's frame
                        // under Home cannot say at first who the dock is entered as (on WebKit the key of its record is
                        // not in this browser yet: nothing of the supervisor's had needed it before this page), and says
                        // exactly that; its host names the account a moment later. Taken for "nobody", it sent the tab
                        // through the sign-in page once more, unasked: the dock held its apps back, the plugins' files
                        // being fetched under Home were cut off, and the sign-in page could not sign a login and said so.
                        const byItself = went.slice(wentFrom).filter((to) => {
                            const at = new URL(to);
                            return at.host === `supervisor.${root}` && at.pathname === "/sign-in.html" && at.searchParams.get("quiet") === "1" && !at.searchParams.has("vg");
                        });
                        const complained = said.slice(heard).filter((line) => /^error: /.test(line) && /host:login|No key for this account|not known to this device|Error fetching .* of plugin/.test(line));
                        // (Three marks of that one round, each looked for by itself and all that are found said together.
                        // Held against Home's carry.ts taking the frame's "cannot say" for nobody at once, built and
                        // installed in place of the tree's page.)
                        const unasked = [
                            byItself.length ? `HOME SENT THE TAB THROUGH THE SIGN-IN PAGE BY ITSELF ${byItself.length} time(s) on the way in from the invite: nobody needed that round` : "",
                            heldBack ? `HOME'S DOCK HELD ITS APPS BACK ${heldBack} time(s) on the way in (its mark that this browser cannot act as ${B}): the supervisor's frame had only not said yet who the dock is entered as` : "",
                            complained.length ? `on the way in the pages' consoles said ${complained.length} time(s) that a login could not be signed or a plugin not fetched: ${[...new Set(complained.map((line) => line.replace(/[A-Za-z0-9_:#]{10,}/g, "…").slice(0, 80)))].join(" | ")}` : "",
                        ].filter(Boolean);
                        check(unasked.length === 0, unasked.join("; AND "));
                        return `${B}: "${words.words.slice(0, 120)}"; Home made no round by itself and never held its apps back; the welcome: Profile's page alone; the passkey was asked for ${deviceB.asked.length === 1 ? "once" : `${deviceB.asked.length} times, each to make it`}; in Home ${(took / 1000).toFixed(1)} s after their last press`;
                    },
                );
            } finally {
                await context.close().catch(() => {});
                [context, page] = first;
            }
        };
        const link = LINKS[views.indexOf(view)];
        if (process.env.MAKE_INVITE) {
            let made;
            await step(`${A} makes an invite in the Invite app`, async () => (made = await makeInvite()));
            await takes(made, A, false);
            await step(`${A} makes a second invite`, async () => (made = await makeInvite()));
            await takes(made, A, true);
        } else if (!link) console.log(`NOT RUN [${view}] a person's invite: no link of one was given (INVITE_LINKS, INVITE_MAKER) and the walk was not told to make one (MAKE_INVITE)`);
        else await takes(link, MAKER, false);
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
