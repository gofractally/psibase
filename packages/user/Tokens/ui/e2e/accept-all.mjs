// "ACCEPT ALL" IN THE WALLET (gofractally/psibase#2549), end to end in a real browser against a running node: the
// transfers that wait for a person are accepted by ONE button, with ONE approval, in ONE transaction; in both
// places a waiting transfer is shown (Activity, and a token's own screen).
//
//   PSIBASE_HOST=<the network's name> PSIBASE_CA=<the DIRECTORY of the chain's CA> \
//   PSIBASE=<the psibase client> CHAIN_DIR=<the node's directory> node accept-all.mjs <port>
//     ENGINE=webkit|chromium   (chromium)
//     HASHED_USER=1            the person's name is one the chain's coder hashes (else: a readable one)
//     PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core> (else: where this is run)
//     LIMIT=<ms> (420000)      the walk ends at its limit, saying where it was
//     SHOTS=<a directory>      pictures of the approval, where given
//     NETWORK_TOKEN_ID=<number>  the network's token, NEEDED: the walk pays in it and reads its fuel
//                              (chain-cli.mjs; no service of the chain is asked which token it is)
//
// A chain booted by tools/apps-demo/demo-chain.sh (the wallet, sign-up, billing on). The person is a new account
// with a passkey (in WebKit a software one: Vault/e2e/soft-passkey.mjs, as Home's safari-walk.mjs; Playwright's
// WebKit is not Safari, and is run on an lvh.me-shaped name, never *.localhost). The SENDERS are accounts of the
// command line (chain-cli.mjs): what they send is not the wallet's to make.
//
// WHAT IT HOLDS (each a line "ok" / "FAIL"; the first failure ends it), and the fault each catches:
//   1-3. set-up: the person signs up, the wallet opens in Home as them, and they accept a second token by taking
//        its first payment on that token's own screen (nothing of "accept all" is claimed by these).
//   4.   Activity, with three transfers waiting from two senders in two tokens the person has accepted, and a
//        fourth of a token they have not: the button says "Accept all (3)". FAULT: a count that includes a first
//        payment of a token; no button; a button a row.
//   5.   a press: ONE approval, which names the count and the total of each token; nothing is sent before its own
//        button. FAULT: a transaction at the first press; an approval a row; totals that are not the rows'.
//   6.   while the transaction is on its way the three rows say they are being accepted and offer nothing, and
//        the fourth still offers its own. FAULT: rows that can be pressed twice; a mark the page made up.
//   7.   after it: the three rows are gone, the fourth is there, both balances are up by the totals, and the
//        browser pushed EXACTLY ONE transaction. FAULT: a transaction a row; a row left; a balance read stale.
//   8.   a token's own screen, two more of that token waiting: "Claim all (2)" there, its approval names that
//        token alone, one push, both rows gone. FAULT: the token's button takes every token's rows.
//   9.   seventeen waiting: "Accept the first 16 of 17", the approval says one stays, ONE push takes sixteen and
//        one stays listed; and what the sixteen cost in fuel, read from the billing service. FAULT: a bound the
//        chain does not take in one transaction; words that say all where one stays.
import { createRequire } from "node:module";
import fs from "node:fs";
import path from "node:path";
import tls from "node:tls";
import { createHash } from "node:crypto";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { requireCli } from "./chain-cli.mjs";
import { act, heldFor, noRows, rowButton } from "./groups.mjs";
import { hashedName, kindOf, numberText, readableName } from "./names.mjs";

const port = process.argv[2];
const name = process.env.PSIBASE_HOST;
if (!/^\d+$/.test(port ?? "") || !name) {
    console.error("usage: PSIBASE_HOST=<the network's name> node accept-all.mjs <port>");
    process.exit(2);
}
const root = `${name}:${port}`;
const originOf = (app) => `https://${app}.${root}`;
const HOME = originOf("home");
const engineName = process.env.ENGINE ?? "chromium";
const LIMIT = Number(process.env.LIMIT ?? 420000);
const T = 45000;
const require = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"));
const pw = require("playwright-core");
if (!pw[engineName]) {
    console.error(`ENGINE is ${engineName}: webkit or chromium`);
    process.exit(2);
}
const cli = requireCli(port);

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

/** WebKit under Playwright only: a shared worker's first contact with a host (Home's safari-walk.mjs, THE CERTIFICATE). */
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
// (A name is 8 to 10 characters.) The person, and the two accounts of the command line that send to them.
// THE PERSON'S NAME IS OF THE KIND THE RUN ASKS FOR (names.mjs: which of two names of one length is hashed depends
// on its letters). Left to chance, about half the runs signed up a hashed account and ended at the fuel step with
// "no request of this browser's pages carried <name>'s token": see `bearer` below.
const A = process.env.HASHED_USER === "1" ? hashedName("aa") : readableName("aa");
console.log(`the person: ${kindOf(A)}`);
const [S1, S2] = [`sa${rand()}x`, `sb${rand()}y`];

/** Every transaction the browser pushed (a POST to a `/push_transaction`), and the person's token where a request carries it. */
const pushes = [];
let bearer;
/** While set, a push is held this long before it goes on: so that what the page shows meanwhile can be read. */
let hold = 0;
await context.route(
    (url) => url.pathname.endsWith("/push_transaction"),
    async (route) => {
        if (hold) await new Promise((done) => setTimeout(done, hold));
        await route.continue();
    },
);
context.on("request", async (r) => {
    if (r.method() === "POST" && new URL(r.url()).pathname.endsWith("/push_transaction")) pushes.push(r.url());
    const a = (await r.allHeaders().catch(() => ({})))["authorization"];
    if (!a?.startsWith("Bearer ")) return;
    try {
        // (A token names its account by the text of the account's NUMBER: the name itself where it is readable, `#`
        // and thirteen letters where it is hashed. Compared with the spelling, a hashed person's token was never found.)
        if (JSON.parse(Buffer.from(a.slice(7).split(".")[1], "base64url").toString()).sub === numberText(A)) bearer = a.slice(7);
    } catch {
        /* not an account's token */
    }
});
const went = [];
context.on("page", (page) => page.on("framenavigated", (f) => f === page.mainFrame() && went.push(f.url())));
let page = await context.newPage();
const press = (locator) => locator.click({ timeout: T });
const visible = (p, selector) => p.locator(selector).first().isVisible().catch(() => false);
const account = (p) => p.evaluate(() => window.__home?.account).catch(() => undefined);
const text = async (p) => (await p.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
const short = (u) => u.replace(/^https:\/\//, "").replace(`.${root}`, "").slice(0, 90);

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
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        for (const p of context.pages()) console.log(`     window at ${short(p.url())}: "${(await text(p)).slice(0, 200)}"`);
        const frame = page.frames().find((f) => f.url().startsWith(originOf("tokens")));
        if (frame) console.log(`     the wallet at ${short(frame.url())}: "${(await frame.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 700)}"`);
        console.log(`     the browser's pushes so far: ${pushes.length}`);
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

// ------------------------------------------------------------------ the wallet, in Home's dock

/** The wallet's frame under Home. */
const walletFrame = async () => {
    const end = Date.now() + 90000;
    for (;;) {
        const frame = page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(originOf("tokens")));
        if (frame && (await frame.locator('[data-testid="tabbar"]').first().isVisible().catch(() => false))) return frame;
        if (Date.now() > end) throw new Error(`the wallet did not come up: Home says "${(await text(page)).slice(0, 240)}"`);
        await page.waitForTimeout(300);
    }
};
/** One of the wallet's own screens, by its tab: "Wallet", "Activity". */
const tab = async (name) => {
    const frame = await walletFrame();
    await press(frame.locator('[data-testid="tabbar"]').getByRole("link", { name, exact: true }).first());
    return frame;
};
/** The person's balance of a token, as its row of the wallet's first screen writes it. */
const balanceOf = async (token) => {
    const frame = await tab("Wallet");
    const row = frame.locator(`main [data-testid="token-row"][data-token="${token}"]`);
    await row.waitFor({ timeout: T });
    // (No line of it: none of the token is the person's own. The list has a line only for what is not zero.)
    const own = row.locator('[data-testid="token-amount"]');
    return (await own.count()) ? Number((await own.innerText()).replace(/,/g, "")) : 0;
};
/** The rows of Activity's "Waiting for you", each as { token, words, offers, settling }. */
const waiting = async (frame) =>
    frame.locator('main [data-testid="waiting-for-you"] [data-testid="waiting"]').evaluateAll((rows) =>
        rows.map((row) => ({
            token: Number(row.getAttribute("data-token")),
            words: row.innerText.replace(/\s+/g, " ").trim(),
            offers: [...row.querySelectorAll("button, a[data-testid]")].map((b) => b.innerText.trim()),
            settling: !!row.querySelector('[data-testid="pending-settling"]'),
        })),
    );
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    let last;
    for (;;) {
        try {
            last = await fn();
            if (last === true) return;
        } catch (e) {
            last = e.message;
        }
        if (Date.now() > end) throw new Error(`${what}${typeof last === "string" ? `: ${last}` : ""}`);
        await page.waitForTimeout(300);
    }
};

// ------------------------------------------------------------------ the senders (the command line)

const own = (who) => ({ trustee: who, beneficiary: who, kind: 0, tag: "0" });
/** `from` sends `to` this many smallest units of `token`, and it WAITS whatever the receiver does with what it is sent (the flag `WAIT`). */
const sendWaiting = (from, to, token, units, memo) =>
    cli.push([{ sender: from, service: "tokens", method: "transfer", data: { token_id: token, from: own(from), to: own(to), amount: { value: units }, memo, data: "", flags: 2, terms: 0 } }]);
/** `issuer` makes a token of two places and mints itself some. Its number. */
const newToken = (issuer) => {
    const made = (precision) => cli.pushed([{ sender: issuer, service: "tokens", method: "create", data: { precision, max_issued: { value: 100_000_000 } } }], "tokens", "create");
    let id;
    try {
        id = Number(made(2));
    } catch {
        id = Number(made({ value: 2 }));
    }
    check(Number.isInteger(id) && id > 0, `${issuer} made no token: ${id}`);
    cli.push([{ sender: issuer, service: "tokens", method: "mint", data: { token_id: id, amount: { value: 1_000_000 }, memo: "for a walk" } }]);
    return id;
};
/**
 * The person's fuel as the billing service says it, in the smallest unit of the network's token. WHICH ACCOUNT
 * THAT IS, THE CHAIN SAYS (chain-cli.mjs `billingService`): none is named here. (The question asked of it,
 * `userResources`, is the base's billing service's own: another service that bills answers it or this step fails,
 * saying what it answered.)
 */
const fuelOf = async () => {
    check(bearer, `no request of this browser's pages carried ${A}'s token: the billing service cannot be asked`);
    const bills = cli.billingService();
    check(bills, "the chain says that nobody bills: there is no fuel to read");
    const asker = await pw.request.newContext({ ignoreHTTPSErrors: true });
    const r = await asker.post(`${originOf(bills)}/graphql`, {
        headers: { "Content-Type": "application/graphql", Authorization: `Bearer ${bearer}` },
        data: `query { userResources(account: ${JSON.stringify(A)}) { balanceUnits } }`,
    });
    const body = await r.text();
    await asker.dispose();
    const units = JSON.parse(body)?.data?.userResources?.balanceUnits;
    check(units !== undefined && units !== null, `the billing service answered ${r.status()}: ${body.slice(0, 200)}`);
    return BigInt(units);
};

/**
 * THE BUTTON, ITS APPROVAL, AND THE ONE TRANSACTION. `within`: where the button is looked for. Presses it, holds
 * that nothing was pushed by that press, reads the approval, presses its own button, and waits until the wallet
 * says it is done. Gives back the approval's words and how many transactions the browser pushed for it.
 */
const acceptAll = async (frame, within, { says, title, rest, meanwhile, held = 2500 }) => {
    const button = within.locator('[data-testid="accept-all"]');
    await button.waitFor({ timeout: T });
    check((await button.innerText()).trim() === says, `the button says "${(await button.innerText()).trim()}" and not "${says}"`);
    check((await within.locator('[data-testid="accept-all"]').count()) === 1, "there is more than one such button");
    const before = pushes.length;
    await press(button);
    const approval = frame.locator('[data-testid="accept-all-approval"]');
    await approval.waitFor({ timeout: T });
    const words = (await approval.locator('[data-testid="accept-all-title"]').innerText()).replace(/\s+/g, " ").trim();
    check(title.test(words), `the approval says "${words}"`);
    const kept = (await approval.locator('[data-testid="accept-all-rest"]').count()) ? (await approval.locator('[data-testid="accept-all-rest"]').innerText()).trim() : "";
    check(rest ? rest.test(kept) : kept === "", `the approval says of what stays: "${kept}"`);
    check((await frame.locator('[data-testid="accept-all-approval"]').count()) === 1, "more than one approval is up");
    await page.waitForTimeout(700);
    check(pushes.length === before, `the first press pushed ${pushes.length - before} transaction(s): nothing is sent before the approval's own button`);
    if (process.env.SHOTS) await page.screenshot({ path: path.join(process.env.SHOTS, `accept-all-${engineName}-${before}.png`) }).catch(() => undefined);
    const submit = approval.locator('[data-testid="accept-all-submit"]');
    check((await submit.innerText()).trim() === "Accept all", `the approval's button says "${(await submit.innerText()).trim()}"`);
    // (`held`: how long the push is kept back while `meanwhile` reads what the page shows.)
    hold = meanwhile ? held : 0;
    await press(submit);
    let seen;
    if (meanwhile) seen = await meanwhile();
    await frame.locator("[data-sonner-toast]").filter({ hasText: "They are in your balance" }).first().waitFor({ timeout: 90000 });
    hold = 0;
    await approval.waitFor({ state: "detached", timeout: T });
    return { words, pushed: pushes.length - before, seen };
};

let PSI, CAT, DOG;
try {
    await step(`set-up: a new person (${A}) signs up from Home with a passkey, and two senders (${S1}, ${S2}) are made at the command line`, async () => {
        await page.goto(`${HOME}/`);
        await page.waitForSelector('#welcome [data-do="sign-in"]', { timeout: T });
        await press(page.locator('#welcome [data-do="sign-in"]:visible').first());
        await through(A);
        PSI = cli.networkToken();
        check(PSI, "no token is named as the network's: set NETWORK_TOKEN_ID to its number (chain-cli.mjs)");
        cli.account(S1);
        cli.account(S2);
        CAT = newToken(S1);
        DOG = newToken(S2);
        return `the network's token is #${PSI}; ${S1} issues #${CAT}, ${S2} issues #${DOG}`;
    });

    await step(`set-up: the wallet opens in Home as ${A} (the App Store's page adds it where it is not one of their apps yet)`, async () => {
        await page.goto(`${HOME}/@tokens/`);
        const end = Date.now() + 60000;
        for (;;) {
            const store = page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(originOf("appstore")));
            const add = store?.locator('[data-testid="add-app"]');
            if (add && (await add.isVisible().catch(() => false))) {
                await press(add);
                break;
            }
            if (page.frames().some((f) => f.url().startsWith(originOf("tokens")))) break;
            check(Date.now() < end, `neither the wallet nor the App Store's page for it came up: Home says "${(await text(page)).slice(0, 240)}"`);
            await page.waitForTimeout(300);
        }
        const had = await balanceOf(PSI);
        check(Number.isFinite(had) && had >= 1, `the balance of the network's token reads ${had}`);
        return `${had} of #${PSI}`;
    });

    await step(`set-up: ${A} accepts #${CAT} by taking its first payment on that token's own screen`, async () => {
        sendWaiting(S1, A, CAT, 100, "the first of it");
        const frame = await tab("Activity");
        const row = frame.locator(`main [data-testid="waiting-for-you"] [data-testid="waiting"][data-token="${CAT}"]`);
        await row.waitFor({ timeout: T });
        // (One waits, of a token not accepted: no button over the list.)
        check((await frame.locator('main [data-testid="accept-all"]').count()) === 0, "one transfer waits, of a token not accepted, and the button is shown");
        await press(row.locator('[data-testid="review-token"]'));
        const main = frame.locator("main");
        const first = heldFor(main, S1, { what: "waiting" });
        await first.first().waitFor({ timeout: T });
        const label = (await first.first().getByRole("button").allInnerTexts()).find((t) => /terms to claim/.test(t));
        check(label, `the row offers ${JSON.stringify(await first.first().getByRole("button").allInnerTexts())}`);
        await act(frame, first.first(), label.trim(), { submit: "Accept token and claim" });
        await frame.locator("[data-sonner-toast]").filter({ hasText: "It is in your balance" }).first().waitFor({ timeout: 90000 });
        await noRows(first);
        // "Just this once": what is sent of it later still waits, to be accepted.
        const once = frame.getByRole("button", { name: "Just this once", exact: true });
        if (await once.isVisible().catch(() => false)) await press(once);
        const has = await balanceOf(CAT);
        check(has === 1, `the balance of #${CAT} reads ${has}, not 1.00`);
    });

    let before;
    await step(`Activity, with three transfers waiting from two senders in two accepted tokens and one of a token not accepted: the button says "Accept all (3)"`, async () => {
        before = { psi: await balanceOf(PSI), cat: await balanceOf(CAT) };
        sendWaiting(S1, A, PSI, 25_000, "two and a half");
        sendWaiting(S2, A, PSI, 10_000, "one");
        sendWaiting(S1, A, CAT, 300, "three");
        sendWaiting(S2, A, DOG, 500, "of a token not accepted");
        const frame = await tab("Activity");
        await until("four transfers did not come to wait in Activity", async () => (await waiting(frame)).length === 4 || `${(await waiting(frame)).length} wait`);
        const rows = await waiting(frame);
        check(rows.filter((r) => r.token === PSI).length === 2 && rows.filter((r) => r.token === CAT).length === 1 && rows.filter((r) => r.token === DOG).length === 1, `what waits: ${JSON.stringify(rows.map((r) => r.token))}`);
        // Each of the three offers its own Accept; the fourth leads to its token's terms.
        check(rows.filter((r) => r.offers.includes("Accept")).length === 3, `the rows offer ${JSON.stringify(rows.map((r) => r.offers))}`);
        const button = frame.locator('main [data-testid="waiting-for-you"] [data-testid="accept-all"]');
        await button.waitFor({ timeout: T });
        const says = (await button.innerText()).trim();
        check(says === "Accept all (3)", `the button says "${says}"`);
        const [top, first] = await Promise.all([button.boundingBox(), frame.locator('main [data-testid="waiting-for-you"] [data-testid="waiting"]').first().boundingBox()]);
        check(top.y < first.y, "the button is not above the list");
        return `the rows: ${rows.map((r) => `#${r.token}`).join(", ")}`;
    });

    let did;
    await step("a press: ONE approval that names the count and the total of each token, nothing sent before its own button; while the transaction is on its way the three rows say they are being accepted and offer nothing", async () => {
        const frame = await walletFrame();
        did = await acceptAll(frame, frame.locator('main [data-testid="waiting-for-you"]'), {
            says: "Accept all (3)",
            title: /^Accept 3 transfers: 3\.5000 \S.*, 3\.00 \S.*$/,
            meanwhile: async () => {
                let rows = [];
                const end = Date.now() + 2300;
                while (Date.now() < end) {
                    rows = await waiting(frame).catch(() => rows);
                    if (rows.filter((r) => r.settling).length === 3) break;
                    await page.waitForTimeout(100);
                }
                return rows;
            },
        });
        const rows = did.seen;
        const settling = rows.filter((r) => r.settling);
        check(settling.length === 3, `while the transaction was held, ${settling.length} of ${rows.length} rows said they were being accepted: ${JSON.stringify(rows.map((r) => [r.token, r.settling, r.offers]))}`);
        check(settling.every((r) => r.offers.length === 0 && r.token !== DOG), `a row being accepted offers something: ${JSON.stringify(settling.map((r) => r.offers))}`);
        const fourth = rows.find((r) => r.token === DOG);
        check(fourth && !fourth.settling && fourth.offers.length > 0, `the fourth row, which is not taken: ${JSON.stringify(fourth)}`);
        return `"${did.words}"`;
    });

    await step("after it: the three rows are gone and the fourth is there, both balances are up by the totals, and the browser pushed EXACTLY ONE transaction", async () => {
        const frame = await tab("Activity");
        await until("the three rows did not go", async () => (await waiting(frame)).length === 1 || JSON.stringify((await waiting(frame)).map((r) => r.token)));
        const rows = await waiting(frame);
        check(rows[0].token === DOG && !rows[0].settling, `what still waits: ${JSON.stringify(rows)}`);
        check((await frame.locator('main [data-testid="accept-all"]').count()) === 0, "one row waits, of a token not accepted, and the button is still shown");
        check(did.pushed === 1, `the browser pushed ${did.pushed} transactions for it, not one`);
        await until("the balances are not up by the totals", async () => {
            const now = { psi: await balanceOf(PSI), cat: await balanceOf(CAT) };
            return (Math.abs(now.psi - before.psi - 3.5) < 1e-9 && Math.abs(now.cat - before.cat - 3) < 1e-9) || `#${PSI} ${before.psi} -> ${now.psi}, #${CAT} ${before.cat} -> ${now.cat}`;
        });
        return `one push; #${PSI} +3.5000, #${CAT} +3.00`;
    });

    await step(`a token's own screen, two more of #${CAT} waiting and one of #${PSI}: "Claim all (2)" there (its rows say Claim), its approval names that token alone, one push, both rows gone`, async () => {
        const had = await balanceOf(CAT);
        sendWaiting(S1, A, CAT, 125, "one and a quarter");
        sendWaiting(S1, A, CAT, 75, "three quarters");
        sendWaiting(S2, A, PSI, 10_000, "of another token");
        const frame = await tab("Wallet");
        await press(frame.locator(`main [data-testid="token-row"][data-token="${CAT}"]`));
        const main = frame.locator("main");
        const rows = heldFor(main, S1, { what: "waiting" });
        await until("two payments did not come to wait on the token's screen", async () => (await rows.count()) === 2 || `${await rows.count()} wait`);
        const within = main.locator('[data-testid="accept-all-of-token"]');
        // (Here the rows are the plugin's own group rows: each says it is being accepted, in the plugin's words, and offers no Claim.)
        const said = async () => Promise.all((await rows.all()).map(async (row) => ({ words: (await row.innerText()).replace(/\s+/g, " "), claim: await rowButton(row, "Claim").count() })));
        const done = await acceptAll(frame, within, {
            says: "Claim all (2)",
            title: /^Accept 2 transfers: 2\.00 \S[^,]*$/,
            // (A token's screen reads its rows again from the plugin when the plugin says they changed, and that
            // read asks the node for the token's addresses: it takes longer than Activity's, which asks nobody. So
            // the push is held longer here, and the rows are read as one whole until they say it.)
            held: 8000,
            meanwhile: async () => {
                let seen = [];
                for (const end = Date.now() + 7500; Date.now() < end; await page.waitForTimeout(100)) {
                    seen = await said().catch(() => seen);
                    if (seen.length === 2 && seen.every((r) => /Being accepted/.test(r.words) && r.claim === 0)) break;
                }
                return seen;
            },
        });
        check(done.seen.length === 2 && done.seen.every((r) => /Being accepted/.test(r.words) && r.claim === 0), `while the transaction was held the token's rows said: ${JSON.stringify(done.seen)}`);
        check(done.pushed === 1, `the browser pushed ${done.pushed} transactions for it, not one`);
        await noRows(rows);
        check((await within.locator('[data-testid="accept-all"]').count()) === 0, "nothing of the token waits, and its button is still shown");
        await until(`the balance of #${CAT} is not up by 2.00`, async () => Math.abs((await balanceOf(CAT)) - had - 2) < 1e-9);
        // The other token's payment was not taken by this token's button.
        const activity = await tab("Activity");
        await until(`the payment of #${PSI} did not stay waiting`, async () => (await waiting(activity)).some((r) => r.token === PSI));
        return `"${done.words}"; one push; the payment of #${PSI} still waits`;
    });

    await step(`seventeen more waiting (eighteen with the one above): "Accept the first 16 of 18", the approval says two stay, ONE push takes sixteen, and what they cost in fuel`, async () => {
        for (let i = 0; i < 17; i += 1) sendWaiting(i % 2 ? S1 : S2, A, PSI, 1_000 + i, `one of seventeen (${i + 1})`);
        const frame = await tab("Activity");
        const ofPsi = async () => (await waiting(frame)).filter((r) => r.token === PSI).length;
        await until("eighteen payments did not come to wait", async () => (await ofPsi()) === 18 || `${await ofPsi()} wait`, 90000);
        const fuel = await fuelOf();
        const done = await acceptAll(frame, frame.locator('main [data-testid="waiting-for-you"]'), {
            says: "Accept the first 16 of 18",
            title: /^Accept the first 16 of 18 transfers: \d[\d.,]* \S[^,]*$/,
            rest: /^2 more stay listed/,
        });
        check(done.pushed === 1, `the browser pushed ${done.pushed} transactions for it, not one`);
        await until("sixteen did not go and two stay", async () => (await ofPsi()) === 2 || `${await ofPsi()} wait`, 90000);
        // Two of an accepted token wait: the button is there again, for them.
        const again = (await frame.locator('main [data-testid="waiting-for-you"] [data-testid="accept-all"]').innerText()).trim();
        check(again === "Accept all (2)", `with two left the button says "${again}"`);
        let after = await fuelOf();
        for (const end = Date.now() + 8000; after === fuel && Date.now() < end; after = await fuelOf()) await page.waitForTimeout(500);
        return `"${done.words}"; one push; the person's fuel went from ${fuel} to ${after} units of #${PSI} (${fuel - after} for the sixteen)`;
    });
} catch {
    /* said by its step */
} finally {
    clearTimeout(limit);
    await browser.close().catch(() => {});
}
console.log(`${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
