// WHERE THE VISITOR WAS GOING SURVIVES THE SIGN-UP (gofractally/psibase#2532),
// in a browser.
//
// A chain booted by tools/page-load/boot-chain.sh: sign-up is open with the
// development provider, and the sign-up service invites as `signupsvc`
// (tools/signup/open-signup.sh).
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem \
//       node signup-next.mjs <port> <chain-dir>
//
// run from a directory that has playwright-core in node_modules.
//
// A sign-up is begun on the sign-up service's first page with
// `next=<app>/<page in the app>`; the new account arrives in Home at
//
//   /?welcome=<inviter>&invite=<id>&next=<app>/<page>
//
// Only the ADDRESS is looked at: what Home does with `next` is Home's.
//
//   1. a destination with a space, letters outside ASCII, `?`, `&` and `%`
//      in it arrives as that one more member, and reads back as the text
//   2. what is no destination (another site, a scheme, `..`, `user@host`,
//      `\`, too long) is dropped: the sign-up completes, the arrival has no
//      `next`. A FRAGMENT is cut off and the rest is the destination
//      (`home/@exchange/x?y=1#z` is carried as `home/@exchange/x?y=1`); a
//      `#` written `%23` in the text is not a fragment
//   3. `?next=` written by hand into an invite's link does nothing: with a
//      sign-up that named none, none arrives; with one that named its own,
//      its own arrives
//   4. the link of a sign-up that named a destination, opened in ANOTHER
//      browser (with `?next=` added too), arrives with none: the sign-up
//      service tells it to the browser that began the sign-up only
import { chromium } from "playwright-core";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const [port, chainDir] = process.argv.slice(2);
if (!/^\d+$/.test(port ?? "") || !chainDir) {
    console.error("usage: signup-next.mjs <port> <chain-dir>   (PSIBASE_HOST names the network)");
    process.exit(2);
}
const host = process.env.PSIBASE_HOST ?? "psibase.localhost";
const root = `${host}:${port}`;
const S = "https";
const INVITER = process.env.INVITER ?? "signupsvc";
const shots = process.env.SHOTS ?? path.join(chainDir, "shots-next");
fs.mkdirSync(shots, { recursive: true });
const T = 45000;
const rand = () => Array.from({ length: 5 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");

const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });

// ---------------------------------------------------------- the visitor

const virtualPasskeys = async (context, page) => {
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
    });
    return cdp;
};
const watch = (page, log) => {
    page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
    page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
    page.on("response", (r) => r.status() >= 400 && log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 160)}`));
};
/** One visitor: a browser profile of their own, with a device that has passkeys. */
const person = async (label) => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 1000 } });
    const page = await context.newPage();
    const log = [];
    watch(page, log);
    await virtualPasskeys(context, page);
    return { context, page, log, label };
};

let n = 0;
let passed = 0;
const snap = async (page, name) => {
    const file = `${shots}/${String(++n).padStart(2, "0")}-${name}.png`;
    await page.screenshot({ path: file, fullPage: true }).catch(() => {});
    return file;
};
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const step = async (p, label, fn) => {
    p.log.length = 0;
    try {
        const out = await fn(p.page);
        ++passed;
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        for (const page of p.context.pages()) {
            console.log(`     at ${page.url()}  (${await snap(page, "fail")})`);
            console.log("     text: " + (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 500));
        }
        for (const l of p.log.slice(-25)) console.log("     " + l);
        console.log(`\n${passed} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};

/**
 * The sign-up service's first page, reached as a caller reaches it: with `next`, or (undefined) with none.
 * The development provider; then the visitor is at the invite's own address. Returns that address.
 */
const beginSignup = async (page, next) => {
    const query = new URLSearchParams({ app: "home", path: "/" });
    if (next !== undefined) query.set("next", next);
    await page.goto(`${S}://x-signup.${root}/?${query}`);
    await page.waitForSelector("#providers button", { timeout: T });
    await page.click("#providers button >> nth=0");
    await page.waitForURL((url) => url.host === `invite.${root}` && url.pathname.startsWith("/i/"), { timeout: T });
    await page.waitForSelector("#handle", { timeout: T });
    return new URL(page.url());
};

/** What the sign-up service tells the invite's page, asked as that page asks (from the invite's host, with the browser's cookies). */
const toldOnInvitePage = (page, id) =>
    page.evaluate(async (address) => {
        const reply = await fetch(address, { credentials: "include", cache: "no-store" });
        return { status: reply.status, body: await reply.json().catch(() => null) };
    }, `${S}://x-signup.${root}/arrival?invite=${id}`);

/**
 * On an invite's own page: the name, "Create passkey", the vault's window, and Home. Returns THE ARRIVAL: the
 * first address of Home's own page the vault's window was at (Home may rewrite its address afterwards).
 */
const acceptInvite = async (p, name) => {
    const { page, context } = p;
    await page.waitForSelector("#handle", { timeout: T });
    await page.fill("#handle", name);
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
    // (The page asks the sign-up service while the name is typed; a person takes longer over a name than this.)
    await page.waitForLoadState("networkidle", { timeout: T }).catch(() => {});
    const [vault] = await Promise.all([context.waitForEvent("page", { timeout: T }), page.click('button[type="submit"]')]);
    watch(vault, p.log);
    const been = [];
    vault.on("framenavigated", (frame) => frame === vault.mainFrame() && been.push(frame.url()));
    await virtualPasskeys(context, vault);
    const arrivedAt = () => been.map((url) => new URL(url)).find((url) => url.host === `home.${root}` && !url.pathname.startsWith("/common/"));
    const end = Date.now() + 120000;
    while (!arrivedAt()) {
        if (Date.now() > end) throw new Error(`the vault's window did not reach Home: it is at ${vault.url()} (it was at ${been.join(" , ")})`);
        // A passkey asked for before the device was there, or without a press: the page offers the press.
        if (await vault.locator("#act:not([hidden])").isVisible().catch(() => false)) await vault.click("#act").catch(() => {});
        await vault.waitForTimeout(300);
    }
    await vault.waitForFunction((who) => document.getElementById("me")?.textContent?.includes(who), name, { timeout: T });
    p.home = vault;
    return arrivedAt();
};

/** The members of an address's query, in order, as they are written. */
const written = (url) => url.search.slice(1).split("&");
const idOf = (invite) => invite.pathname.slice(3);

// ================================================================ 1

const DESTINATION = "tokens/pending/two words/ünï©ødé/日本語?a=1&b=two words&c=100%&d=%41";
const ENCODED = "tokens/pending/two%20words/%C3%BCn%C3%AF%C2%A9%C3%B8d%C3%A9/%E6%97%A5%E6%9C%AC%E8%AA%9E%3Fa%3D1%26b%3Dtwo%20words%26c%3D100%25%26d%3D%2541";

const a = await person("A");
const A = `a${rand()}one`;
await step(a, "a sign-up begun with a destination arrives in Home with exactly that one more member", async (page) => {
    const invite = await beginSignup(page, DESTINATION);
    check(invite.search === "", `the invite's link has a query: ${invite.search}`);
    check(/^[A-Za-z0-9_-]{22}$/.test(invite.hash.slice(1)), "the invite's link carries more than its secret after #");
    const at = await acceptInvite(a, A);
    await snap(a.home, "arrived-with-next");
    const expected = `?welcome=${INVITER}&invite=${idOf(invite)}&next=${ENCODED}`;
    check(at.pathname === "/" && at.search === expected, `the arrival is ${at.pathname}${at.search}\n     expected /${expected}`);
    check(at.searchParams.get("next") === DESTINATION, `read out of the address, next is ${JSON.stringify(at.searchParams.get("next"))}`);
    check(at.hash === "", `the arrival has a fragment: ${at.hash}`);
    return `${at.pathname}${at.search}`;
});

// ================================================================ 2

const HOSTILE = [
    "https://evil.example/x",
    "//evil.example/x",
    "evil.example/x",
    "javascript:alert(1)/",
    "tokens:443/x",
    "user@tokens/x",
    "tokens/user@evil.example",
    "tokens//evil.example",
    "tokens/a\\b",
    "tokens/../supervisor/x",
    "tokens/%2e%2e/x",
    "tokens/a\nb",
    "Tokens/a",
    "tokens",
    `tokens/${"p".repeat(600)}`,
    `tokens/${"p".repeat(5000)}`,
];
const b = await person("B");
const B = `b${rand()}two`;
await step(b, `what is no destination is dropped, and the sign-up goes on (${HOSTILE.length} shapes)`, async (page) => {
    let invite;
    for (const next of HOSTILE) {
        invite = await beginSignup(page, next);
        const told = await toldOnInvitePage(page, idOf(invite));
        check(told.status === 200 && told.body && told.body.next == null, `begun with ${JSON.stringify(next.slice(0, 60))}, the invite's page is told ${JSON.stringify(told)}`);
    }
    // A FRAGMENT is cut off, and what is before it is carried: a page in the dock, with its query.
    for (const [next, carried] of [
        ["home/@exchange/x?y=1#z", "home/%40exchange/x%3Fy%3D1"],
        ["tokens/a#b", "tokens/a"],
        // (Read out of this page's address once: the text is `home/x%23z`, whose `#` is three characters of the page.)
        ["home/x%23z", "home/x%2523z"],
    ]) {
        invite = await beginSignup(page, next);
        const told = await toldOnInvitePage(page, idOf(invite));
        check(told.status === 200 && told.body?.next === carried, `begun with ${JSON.stringify(next)}, the invite's page is told ${JSON.stringify(told)}\n     expected ${carried}`);
    }
    // (An app's name and a fragment is an app's name alone, which is no destination.)
    invite = await beginSignup(page, "home#z");
    const alone = await toldOnInvitePage(page, idOf(invite));
    check(alone.status === 200 && alone.body && alone.body.next == null, `begun with "home#z", the invite's page is told ${JSON.stringify(alone)}`);
    // ... and that one all the way: the account is made, and its arrival says nothing of a destination.
    const at = await acceptInvite(b, B);
    check(at.search === `?welcome=${INVITER}&invite=${idOf(invite)}`, `the arrival is ${at.pathname}${at.search}`);
    return `${at.pathname}${at.search}`;
});

// ================================================================ 3

const c = await person("C");
const C = `c${rand()}tri`;
await step(c, "`?next=` written into an invite's link by hand does nothing: a sign-up that named none arrives with none", async (page) => {
    const invite = await beginSignup(page, undefined);
    const edited = `${invite.origin}${invite.pathname}?next=tokens/forged&next=https://evil.example/${invite.hash}`;
    await page.goto(edited);
    await page.waitForSelector("#handle", { timeout: T });
    check(new URL(page.url()).searchParams.get("next") === "tokens/forged", "the edited link was not the one opened");
    const at = await acceptInvite(c, C);
    check(at.search === `?welcome=${INVITER}&invite=${idOf(invite)}`, `the arrival is ${at.pathname}${at.search}`);
    return `${at.pathname}${at.search}`;
});

const d = await person("D");
const D = `d${rand()}for`;
await step(d, "... and a sign-up that named its own arrives with its own, whatever the link was made to say", async (page) => {
    const invite = await beginSignup(page, "tokens/mine");
    await page.goto(`${invite.origin}${invite.pathname}?next=evil/forged&welcome=mallory${invite.hash}`);
    const at = await acceptInvite(d, D);
    check(at.search === `?welcome=${INVITER}&invite=${idOf(invite)}&next=tokens/mine`, `the arrival is ${at.pathname}${at.search}`);
    check(written(at).length === 3, `the arrival has ${written(at).length} members`);
    return `${at.pathname}${at.search}`;
});

// ================================================================ 4

const e = await person("E");
const f = await person("F");
const F = `f${rand()}six`;
await step(f, "the link of a sign-up that named a destination, opened in another browser, arrives with none", async (page) => {
    const invite = await beginSignup(e.page, "tokens/for-the-one-who-began");
    const mine = await toldOnInvitePage(e.page, idOf(invite));
    check(mine.body?.next === "tokens/for-the-one-who-began", `the browser that began is told ${JSON.stringify(mine)}`);
    // The whole link, handed on, and made to say more.
    await page.goto(`${invite.origin}${invite.pathname}?next=tokens/for-the-one-who-began${invite.hash}`);
    await page.waitForSelector("#handle", { timeout: T });
    const theirs = await toldOnInvitePage(page, idOf(invite));
    check(theirs.status === 200 && theirs.body?.next == null, `another browser is told ${JSON.stringify(theirs)}`);
    const at = await acceptInvite(f, F);
    check(at.search === `?welcome=${INVITER}&invite=${idOf(invite)}`, `the arrival is ${at.pathname}${at.search}`);
    // Asked from a page that is not the invite's (Home's): refused, and not readable.
    const fromHome = await f.home.evaluate(async (address) => {
        try {
            const reply = await fetch(address, { credentials: "include", cache: "no-store" });
            return `answered ${reply.status}`;
        } catch {
            return "not readable";
        }
    }, `${S}://x-signup.${root}/arrival?invite=${idOf(invite)}`);
    check(fromHome === "not readable", `a page of Home asking the sign-up service was ${fromHome}`);
    return `${at.pathname}${at.search}`;
});

console.log(`\n${passed} passed, 0 failed`);
console.log(`accounts: ${A}, ${B}, ${C}, ${D}, ${F}; screenshots in ${shots}`);
await browser.close();
