// Keys in each app's partition (gofractally/psibase#2334, #2376, #2380): the
// way into an app in a browser that keeps the vault's storage apart under
// each site, in Chromium with the vault's own test switch on (Vault
// ui/src/place.ts): the vault's frames keep what they store per top-level
// origin and do not see what the vault's own pages stored, as in Safari.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node partition.mjs <port>
//
// The entering page is the node's (gofractally/psibase#2380). Against a node
// that does not serve it yet, run it with the stand-ins of
// Vault/e2e/partitioned.mjs (VAULT_ENTER_STANDIN=1, VAULT_TRANSIT_STANDIN=1);
// VAULT_PARTITIONED and VAULT_APPROVE are not wanted: this suite sets the
// switch itself and presses the vault's page itself.
//
// A SIGN-UP ENDS IN HOME, in the vault's window (gofractally/psibase#2532): the steps that begin with one are held to
// that. The visitor's page is then that window (`p.page`), and the app the visitor was on the way to is entered by a
// round of its own.
//
// OPEN CHECKS (open-lines.mjs: red for a filed fault of a page, said as OPEN, and a failure the day they hold) are
// listed below the accounts, each with its issue.
//
// ONE PART NEEDS A PAGE THAT IS NOT ON THE NETWORK (OUTSIDE_PAGE,
// outside-page.mjs): a window of another site, which posts to the frames
// under the wallet's page. THAT PAGE IS SERVED OVER https, on a host name
// that is not the network's, with a leaf of the rig's own CA:
// OUTSIDE_PAGE=https://<that host>[:<port>]/. There is no default address:
// where OUTSIDE_PAGE is not set, or nothing answers at it, that part is
// NOT WALKED and the run says why. An OUTSIDE_PAGE that is not an https
// address is refused: the run ends with 2 and says why, before anything
// is walked and before a browser is started.
import crypto from "node:crypto";

import { outsideLacking, outsidePageOrEnd } from "./outside-page.mjs";

// BEFORE signin-lib.mjs IS LOADED (loading it starts the browser): an OUTSIDE_PAGE that may not be used ends the run
// here, with the reason (outside-page.mjs).
const OUTSIDE_PAGE = outsidePageOrEnd("partition.mjs");
const { PROVIDER, S, SIGN_IN, T, accounts, app, browser, carryOn, check, done, held, openOn, person, prompts, rand, readableName, root, sessionSub, signOutEverywhere, step, wallet, welcome } = await import("./signin-lib.mjs");

const SWITCH = "psibase-vault.test.partitioned";
const VAULT = `${S}://vault.${root}`;
const WALLET = `${S}://${wallet}.${root}`;
const HOME = `${S}://home.${root}`;
const APP = `${S}://${app}.${root}`;
const rootName = root.replace(/:\d+$/, "");
// THE ACCOUNTS: four, each drawn of the readable kind (names.mjs), and the run says so. (The walk reads an account's
// name off pages and out of a statement's bytes, where it stands as it is spelled.)
const A = readableName("pa1");
const B = readableName("pb1");
const C1 = readableName("pc1");
const C2 = readableName("pd1");
accounts({ A, B, C1, C2 });
// (After a sign-up, which ends in Home, an account's first entry into another app takes no passkey: the vault's own
// page hands its frame under the sign-in pages the account's signing key in the visit in which it gives Home's pages
// theirs, gofractally/psibase#3252. The three checks that were open for it are held as every other.)
openOn({
    // OPEN (open-lines.mjs; gofractally/psibase#2905, which decides who leads the visitor there): a press in the wallet
    // that needs a key its pages do not hold, or one that no longer stands, leads nowhere; the person is told and left
    // on the page.
    "no-key-led-to-the-passkey-and-back": { issue: "2905", says: [/^pressed "Create token" with no key for \S+ under the wallet's pages: led nowhere, the page is still \/issuer$/] },
    "vault-locked-led-to-the-passkey-and-back": { issue: "2905", says: [/^pressed "Create token" with \S+'s vault locked: led nowhere, the page is still \/issuer$/] },
});

/** A visitor whose browser keeps the vault's storage apart under each site. */
const visitor = async (label) => {
    const p = await person(label, true);
    await p.context.addInitScript((key) => {
        if (location.hostname.startsWith("vault.")) localStorage.setItem(key, "1");
    }, SWITCH);
    p.requests = [];
    p.context.on("request", (r) => p.requests.push({ url: r.url(), method: r.method(), body: r.postData() ?? "" }));
    /** What the vault's own page on the way into an app showed, each time it was reached. */
    p.grants = [];
    return p;
};

/**
 * Watches for the vault's page on the way into an app (`/grant.html`) and
 * does what a visitor would: where it asks, presses the control once it is
 * active (`approve`) or the way out; where it only shows, waits. What it
 * showed is noted in `p.grants`. (`approve` null: it only looks, and
 * presses nothing.)
 */
const atGrantPage = (p, approve = true) => {
    let seen = "";
    let busy = false;
    const timer = setInterval(async () => {
        if (busy) return;
        busy = true;
        try {
            const at = new URL(p.page.url());
            if (at.host !== `vault.${root}` || at.pathname !== "/grant.html") return;
            const title = ((await p.page.textContent("#title", { timeout: 500 })) ?? "").trim();
            const key = `${p.page.url()}\n${title}`;
            if (key === seen) return;
            if (/ can now use /.test(title)) {
                seen = key;
                p.grants.push({ kind: "shown", title });
            } else if (/^Let .* use .*\?$/.test(title)) {
                // (Seen as it is first shown: the control is not active yet.)
                const early = await p.page.isDisabled("#act").catch(() => undefined);
                seen = key;
                // NOTED AS IT IS SEEN, before the control is waited for: what carries a sign-up on presses the control
                // of the vault's pages too (signup-steps.mjs `carryOn`) and may be the first to; the page asked all the same.
                const asked = { kind: "asked", title, lede: "", inactiveAtFirst: early };
                p.grants.push(asked);
                asked.lede = ((await p.page.textContent("#lede", { timeout: 500 }).catch(() => "")) ?? "").trim();
                if (approve === null) return;
                await p.page.waitForSelector("#act:not([disabled])", { timeout: 5000 });
                await p.page.click(approve ? "#act" : "#cancel", { timeout: 5000 });
            }
        } catch {
            // Between pages.
        } finally {
            busy = false;
        }
    }, 120);
    return () => clearInterval(timer);
};

/** What the vault's origin keeps, by database and record id: read from a tab of the vault's origin that runs no script. */
const vaultKeeps = async (p) => {
    const tab = await p.context.newPage();
    try {
        await tab.goto(`${VAULT}/assets/nothing-here`);
        return await tab.evaluate(async () => {
            const out = {};
            for (const d of await indexedDB.databases()) {
                const db = await new Promise((ok, no) => {
                    const r = indexedDB.open(d.name);
                    r.onsuccess = () => ok(r.result);
                    r.onerror = () => no(r.error);
                });
                const names = [...db.objectStoreNames];
                out[d.name] = names.length
                    ? await new Promise((ok) => {
                          const q = db.transaction(names[0]).objectStore(names[0]).getAll();
                          q.onsuccess = () => ok(q.result.map((r) => ({ id: String(r?.id ?? ""), epoch: r?.epoch, app: r?.app, account: r?.account, at: r?.at })));
                      })
                    : [];
                db.close();
            }
            return out;
        });
    } finally {
        await tab.close();
    }
};
const partitionOf = (keeps, origin) => keeps[`psibase-vault@${origin}`] ?? [];
const grantsIn = (keeps, origin) => partitionOf(keeps, origin).filter((r) => r.id.startsWith("grant:"));

/** Something done from a tab of the vault's own origin (as the vault's own code would). */
const asVault = async (p, fn, arg) => {
    const tab = await p.context.newPage();
    try {
        await tab.goto(`${VAULT}/assets/nothing-here`);
        return await tab.evaluate(fn, arg);
    } finally {
        await tab.close();
    }
};
/** Deletes the copies of grants kept under `origin`'s pages (as when the browser clears that storage). Returns how many there were. */
const dropGrantsUnder = (p, origin) =>
    asVault(
        p,
        async (name) => {
            const db = await new Promise((ok, no) => {
                const r = indexedDB.open(name);
                r.onsuccess = () => ok(r.result);
                r.onerror = () => no(r.error);
            });
            const run = (mode, fn) =>
                new Promise((ok, no) => {
                    const q = fn(db.transaction("vaults", mode).objectStore("vaults"));
                    q.onsuccess = () => ok(q.result);
                    q.onerror = () => no(q.error);
                });
            const ids = (await run("readonly", (st) => st.getAllKeys())).map(String).filter((id) => id.startsWith("grant:"));
            for (const id of ids) await run("readwrite", (st) => st.delete(id));
            db.close();
            return ids.length;
        },
        `psibase-vault@${origin}`,
    );
const b64url = (bytes) => Buffer.from(bytes).toString("base64url");
/** The note that an account was chosen for an app, as the vault's frame in the sign-in page leaves it. */
const leaveChosen = (p, note) =>
    asVault(
        p,
        async (value) => (await fetch("/common/transit/chosen", { method: "PUT", headers: { "Content-Type": "text/plain" }, body: value })).status,
        b64url(Buffer.from(JSON.stringify({ v: 1, at: Date.now(), ...note }))),
    );
/** A request as the vault's frame makes one, with a key pair of this script's own: what a page's own script could forge. */
const forgedRequest = async () => {
    const pair = await crypto.webcrypto.subtle.generateKey({ name: "ECDH", namedCurve: "P-256" }, true, ["deriveBits"]);
    const point = new Uint8Array(await crypto.webcrypto.subtle.exportKey("raw", pair.publicKey));
    return { pair, request: b64url(Buffer.concat([Buffer.from([1, 0]), point, crypto.randomBytes(16)])) };
};
/** The vault's page on the way into `forApp`, opened by an address alone, with a request. Returns what it showed and where it led. */
const openGrantPage = async (p, forApp, request, approve) => {
    p.grants.length = 0;
    p.visited.length = 0;
    const stop = atGrantPage(p, approve);
    try {
        const back = `${SIGN_IN}?${new URLSearchParams({ step: "manage", app: forApp, path: "/" })}`;
        await p.page.goto(`${VAULT}/grant.html?${new URLSearchParams({ account: A, app: forApp, enter: request, owner: "0", active: "0", return: back })}`);
        await p.page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
        await p.page.waitForTimeout(300);
    } finally {
        stop();
    }
    const returned = p.visited.find((u) => new URL(u).host === `supervisor.${root}` && new URL(u).searchParams.get("vg") === "1") ?? "";
    return { showed: p.grants.map((g) => g.kind), sealed: new URLSearchParams(new URL(returned || SIGN_IN).hash.slice(1)).get("vg"), error: new URL(returned || SIGN_IN).searchParams.get("vg_error") };
};

/**
 * Waits until the visitor is on a page of `host` that is the app's own: not
 * the entering page, which is on the app's host too (and, where a stand-in
 * answers the gate's redirect, at the very address that was asked for).
 */
const arrived = async (page, host, ms = 60000) => {
    const end = Date.now() + ms;
    for (;;) {
        try {
            const at = new URL(page.url());
            if (at.host === `${host}.${root}` && !at.pathname.startsWith("/common/enter") && (await page.locator('script[src="/common/enter.js"]').count()) === 0) {
                await page.waitForTimeout(400);
                const now = new URL(page.url());
                if (now.host === `${host}.${root}` && !now.pathname.startsWith("/common/enter") && (await page.locator('script[src="/common/enter.js"]').count()) === 0) return;
            }
        } catch {
            // Between pages.
        }
        if (Date.now() > end) throw new Error(`did not arrive at ${host}; at ${page.url().slice(0, 120)}`);
        await page.waitForTimeout(150);
    }
};

/**
 * The app's session is gone (as when it ran out). And some seconds pass:
 * a visitor who is back on the sign-in page within eight seconds of being
 * sent into an app is taken to have been sent back by the app, which this
 * is not.
 */
const sessionGone = async (p, host) => {
    await p.context.clearCookies({ name: "__Host-SESSION", domain: `${host}.${rootName}` });
    await p.page.waitForTimeout(8500);
};

const toIssue = async (page) => {
    await page.goto(`${WALLET}/`);
    await page.getByRole("link", { name: "Issue", exact: true }).first().click({ timeout: T });
    await page.locator("#create-precision").waitFor({ timeout: T });
};
/** (A token has its issuer's name for it, which is asked for with the rest: "ta", "tb", ... as they are asked for here.) */
let tokensNamed = 0;
const createToken = async (page) => {
    await page.fill("#create-name", `t${String.fromCharCode(97 + tokensNamed++)}`);
    await page.fill("#create-precision", "4");
    await page.fill("#create-max", "1000");
    await page.getByRole("button", { name: "Create token" }).click();
};
/**
 * After "Create token" where the wallet's pages hold no key that stands: whether the visitor is led on from the page
 * they are on (`led`: they are at the vault's), and where they are if they are not. A minute is waited; where the
 * form shows that it was refused, five seconds more are enough. (What the form says is not read: it is not this walk's.)
 */
const ledOn = async (page) => {
    for (const end = Date.now() + 60000; Date.now() < end; ) {
        if (new URL(page.url()).host === `vault.${root}`) return { led: true };
        if ((await page.locator('[data-testid="create-refused"]').count().catch(() => 0)) > 0) {
            await page.waitForTimeout(5000);
            if (new URL(page.url()).host === `${wallet}.${root}`) break;
        }
        await page.waitForTimeout(200);
    }
    return { led: false, at: new URL(page.url()).pathname };
};
/** What a person can do where they are led nowhere: the accounts, "Continue as" `name` for the wallet, and on to it. */
const chosenAgain = async (p, name) => {
    await p.page.goto(`${SIGN_IN}?step=account&app=${wallet}&path=/`);
    await p.page.locator(`#acct-list button:has-text("Continue as ${name}")`).first().click({ timeout: T });
    await carryOn(p, name, { host: `${wallet}.${root}`, switching: true });
    await arrived(p.page, wallet);
};
const tokens = (page) => page.locator("main [data-token]").evaluateAll((els) => [...new Set(els.map((e) => e.getAttribute("data-token")))]);
const tokenMade = (page, before) =>
    page.waitForFunction((n) => new Set([...document.querySelectorAll("main [data-token]")].map((e) => e.getAttribute("data-token"))).size > n, before, { timeout: 60000 });
const route = (p) =>
    p.visited
        .map((u) => new URL(u).host.split(".")[0] + new URL(u).pathname)
        .filter((v, i, all) => v !== all[i - 1])
        .join(" > ");
/** The sealed grants that passed through addresses in this step. */
const sealedSeen = (p) => [...new Set(p.visited.map((u) => new URLSearchParams(new URL(u).hash.slice(1))).flatMap((f) => [f.get("vg"), f.get("grant")]).filter(Boolean))];
const transit = (p, what) => p.requests.filter((r) => new URL(r.url).host === `vault.${root}` && new URL(r.url).pathname === `/common/transit/${what}`);
const posted = (p, host) => p.requests.filter((r) => r.method === "POST" && r.url.split("#")[0] === `${S}://${host}.${root}/common/enter`);

/** The statements (that an app is entered as an account whose keys its pages hold: Vault enter/statement.ts) that passed through addresses in this step. */
const statementsSeen = (p) => sealedSeen(p).filter((g) => g.startsWith("s1."));
/** Whose grant under `origin`'s pages was placed (or stated to be entered) last. */
const placedLast = async (p, origin) => grantsIn(await vaultKeeps(p), origin).sort((x, y) => (y.at ?? 0) - (x.at ?? 0))[0]?.account;
/** Waits until the page names `name`, and says what it shows if it never does. */
const pageNames = async (p, name, what) => {
    const end = Date.now() + T;
    for (;;) {
        const text = (await p.page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
        if (text.includes(name)) return text;
        if (Date.now() > end) throw new Error(`${what}: the page does not name ${name}: "${text.slice(0, 200)}"`);
        await p.page.waitForTimeout(300);
    }
};
/** From the accounts on the sign-in page, as an app's menu leads to them: "Continue as" `name` for `host`, and on to it. */
const continueAs = async (p, name, host) => {
    await p.page.goto(`${SIGN_IN}?step=account&app=${host}&path=/`);
    await p.page.locator(`#acct-list button:has-text("Continue as ${name}")`).first().click({ timeout: T });
    await arrived(p.page, host);
};

// ------------------------------------------------------------- the run

const a = await visitor("A");

await step(a, `FIRST ENTRY, end to end: ${A} signs up on the way to the wallet. The sign-up ends in Home, in the vault's window: the vault's passkey page is visited once, and the vault's own page says there that Home can now use the account. Going on to the wallet, the visitor passes the vault's own page once more, which asks there (nobody pressed anything for the wallet); the wallet's pages have the account's keys when the visitor arrives; the passkey was used once in all`, async () => {
    const stop = atGrantPage(a);
    let did = [];
    try {
        await a.page.goto(`${WALLET}/`);
        await welcome(a.page);
        await a.page.click(PROVIDER);
        // (A sign-up goes on in the vault's window, which is the visitor's page from there: `a.page`, not the page this began on.)
        did = await carryOn(a, A, { host: `${wallet}.${root}` });
    } finally {
        stop();
    }
    a.sealedAtFirst = sealedSeen(a);
    check((await sessionSub(a, wallet)) === A, `the wallet's session is ${await sessionSub(a, wallet)}`);
    check((await sessionSub(a, "home")) === A, `Home's session is ${await sessionSub(a, "home")}`);
    check(did.join() === "how,name,to-app", `the visitor had to: ${did.join(", ")}`);
    const by = route(a).split(" > ");
    // The vault's own page on the way into an app, once for each: for Home it shows (the account was made in that
    // window a moment before); for the wallet, where nobody pressed anything, it asks.
    check(
        a.grants.length === 2 && a.grants[0].kind === "shown" && a.grants[0].title === `home.${rootName} can now use ${A}` && a.grants[1].title.includes(`${wallet}.${rootName}`) && a.grants[1].title.includes(A),
        `the vault's page: ${JSON.stringify(a.grants)}`,
    );
    check(by.filter((v) => v === "vault/grant.html").length === 2, `the visitor went by ${route(a)}`);
    // THE PASSKEY IS USED ONCE, where it is made: the vault's passkey page is loaded that once (in the window the
    // sign-up goes on in), and the wallet is entered without it.
    const passkeyPages = a.requests.filter((r) => r.method === "GET" && r.url.split(/[?#]/)[0] === `${VAULT}/passkey.html`).length;
    check(
        prompts(a).create === 1 && prompts(a).get === 0 && passkeyPages === 1 && a.grants[1].kind === "asked",
        `the passkey: ${JSON.stringify(prompts(a))}; the vault's passkey page was loaded ${passkeyPages} time(s); for the wallet the vault's page ${a.grants[1].kind}`,
    );
    const keeps = await vaultKeeps(a);
    const own = (keeps["psibase-vault"] ?? []).map((r) => r.id);
    check(own.includes("own-page") && own.some((id) => id.endsWith(`:${A}`)) && own.some((id) => id.startsWith("key:")), `the vault's own storage holds ${own}`);
    for (const [origin, name] of [[HOME, "home"], [WALLET, wallet]]) {
        const placed = grantsIn(keeps, origin);
        check(placed.length === 1 && placed[0].app === name && placed[0].epoch === 1, `under ${name}'s pages: ${JSON.stringify(partitionOf(keeps, origin))}`);
        // The partition holds a grant and nothing of the vault's own: no vault, no key of the key store, no mark.
        check(!partitionOf(keeps, origin).some((r) => r.id.startsWith("key:") || r.id.endsWith(`:${A}`) && !r.id.startsWith("grant:") || r.id === "own-page" || r.id === "enter-key"), `under ${name}'s pages: ${JSON.stringify(partitionOf(keeps, origin))}`);
    }
    return `by way of ${route(a)}`;
});

await step(a, "WHAT THE NODE WAS SENT on that way: for each of the two apps the sealed one-time key of its pages' keys, left once and taken once by the frame; the sealed keys themselves went in an address's fragment and in no request; and the sign-up's two sign-ins, each left once and taken once", async () => {
    // (The keys for an app's pages come from the vault's own page sealed, in the fragment of the sign-in page's
    // address, and their one-time key, sealed too, is left with the node for the frame: gofractally/psibase#2380.)
    const sealed = a.sealedAtFirst;
    check(sealed.length === 2 && sealed.every((s) => /^[A-Za-z0-9_-]{200,}$/.test(s)), `sealed keys seen in addresses: ${sealed.map((s) => s.length)}`);
    const carrying = a.requests.filter((r) => sealed.some((s) => r.url.split("#")[0].includes(s) || r.body.includes(s)));
    check(carrying.length === 0, `the sealed keys were in a request: ${carrying.map((r) => r.method + " " + r.url.slice(0, 80))}`);
    /** What was left with the node under `slot`: `times` times, each left and then taken before the next. */
    const leftAndTaken = (slot, times) => {
        const puts = transit(a, slot).filter((r) => r.method === "PUT");
        const takes = transit(a, `${slot}/take`).filter((r) => r.method === "POST");
        check(puts.length === times && takes.length === times, `${slot} was left ${puts.length} time(s) and taken ${takes.length}, not ${times} each`);
        const order = [...puts, ...takes].sort((x, y) => a.requests.indexOf(x) - a.requests.indexOf(y)).map((r) => r.method);
        check(order.join() === Array.from({ length: times }, () => "PUT,POST").join(), `${slot} was not left and then taken, each in turn: ${order}`);
        return puts.map((r) => r.body);
    };
    // HPKE: 65 bytes of the sender's point, the 32-byte key, a 16-byte tag: 113 bytes, 151 characters.
    const keys = leftAndTaken("key", 2);
    check(keys.every((k) => /^[A-Za-z0-9_-]{151}$/.test(k)), `the sealed one-time keys are ${keys.map((k) => k.length)} characters`);
    // The account's sign-in to Home, where the sign-up ends, and its sign-in to the supervisor itself: each left once and taken once, each named for its own.
    const signIns = [leftAndTaken("login/home", 1)[0], leftAndTaken("login/supervisor", 1)[0]];
    check(signIns.every((s) => s.startsWith(`${A}.`)), "a sign-in was left under another name than the account's");
    // The sign-up service was told the ticket, the name and two public keys, and nothing of the rest.
    const told = a.requests.filter((r) => new URL(r.url).host === `x-signup.${root}` && r.method === "POST");
    check(told.every((r) => ![...sealed, ...keys].some((s) => r.body.includes(s))), "the sign-up service was sent what was sealed for an app's pages");
    // The frame's request (its public half) went to the sign-in page and the vault's own pages in addresses, and nowhere else.
    const withRequest = a.requests.filter((r) => /[?&]enter=/.test(r.url)).map((r) => new URL(r.url).host.split(".")[0] + new URL(r.url).pathname);
    check(withRequest.every((w) => w === "supervisor/sign-in.html" || w === "vault/passkey.html" || w === "vault/grant.html"), `the request was sent to ${[...new Set(withRequest)]}`);
    return `sealed keys of ${sealed.map((s) => s.length).join(" and ")} characters, in no request; their sealed one-time keys of 151, each left once and taken once; two sign-ins, each once`;
});

let before = [];
await step(a, "A TRANSACTION SIGNED FROM THE PARTITION'S GRANT: a token is created in the wallet; the passkey is not asked for and the visitor goes nowhere", async (page) => {
    await toIssue(page);
    before = await tokens(page);
    a.log.length = 0;
    a.visited.length = 0;
    await createToken(page);
    await tokenMade(page, before.length);
    check(a.visited.every((u) => new URL(u).host === `${wallet}.${root}`), `the visitor went by ${route(a)}`);
    check(prompts(a).get === 0 && prompts(a).create === 0, `the passkey: ${JSON.stringify(prompts(a))}`);
    return `tokens: ${(await tokens(page)).join(", ")}`;
});

await step(a, `THE WALLET'S PAGES HOLD THE ACCOUNT'S KEYS ALREADY (its session is gone, as when it ran out): the wallet is entered again with nothing fetched: the vault's own page is not visited and asks nothing; the frame under the wallet's pages said what it holds by a tag and was told who by a statement the account's key signed, which went in an address fragment and in no request; the page shows the account, and a transaction signs with no passkey`, async (page) => {
    await sessionGone(a, wallet);
    a.grants.length = 0;
    a.requests.length = 0;
    a.visited.length = 0;
    a.log.length = 0;
    const kept = grantsIn(await vaultKeeps(a), WALLET);
    const stop = atGrantPage(a);
    try {
        await page.goto(`${WALLET}/`);
        await arrived(page, wallet);
        await page.waitForTimeout(500);
    } finally {
        stop();
    }
    const by = route(a);
    check(!by.includes("vault/"), `the visitor went by ${by}`);
    check(a.grants.length === 0, `the vault's page: ${JSON.stringify(a.grants)}`);
    check((await sessionSub(a, wallet)) === A, `the wallet's session is ${await sessionSub(a, wallet)}`);
    await pageNames(a, A, "entered again");
    // The request: the form that carries a tag (version 2, one tag: 92 bytes, 123 characters), and no name.
    const toSignIn = a.visited.find((u) => new URL(u).host === `supervisor.${root}` && new URL(u).searchParams.has("enter")) ?? SIGN_IN;
    const request = new URL(toSignIn).searchParams.get("enter") ?? "";
    check(/^Ag[A-Za-z0-9_-]{121}$/.test(request) && !Buffer.from(request, "base64url").includes(Buffer.from(A)), `the request was ${request.length} characters: ${request.slice(0, 8)}`);
    // The statement: in the entering page's address fragment, once, and in no request.
    const statements = statementsSeen(a);
    check(statements.length === 1 && sealedSeen(a).length === 1, `in addresses: ${sealedSeen(a).map((g) => g.slice(0, 6) + "… " + g.length)}`);
    const bytes = Buffer.from(statements[0].slice(3), "base64url");
    check(bytes.length === 142 + wallet.length + A.length && bytes.subarray(0, 20).toString() === "psibase/enter-as/v1\n", `a statement of ${bytes.length} bytes`);
    const carrying = a.requests.filter((r) => r.url.split("#")[0].includes(statements[0]) || r.body.includes(statements[0]) || r.url.split("#")[0].includes(statements[0].slice(3, 40)));
    check(carrying.length === 0, `the statement was in a request: ${carrying.map((r) => r.method + " " + r.url.slice(0, 80))}`);
    // What the node was given for it: its hash, once, and the frame took it once.
    const puts = transit(a, "key").filter((r) => r.method === "PUT");
    const takes = transit(a, "key/take").filter((r) => r.method === "POST");
    check(puts.length === 1 && takes.length === 1 && /^s1\.[A-Za-z0-9_-]{43}$/.test(puts[0].body), `left with the node: ${puts.map((r) => r.body.length)}; taken ${takes.length} time(s)`);
    check(posted(a, wallet).length === 1, `the session came back to the entering page ${posted(a, wallet).length} time(s)`);
    // Nothing was placed: the grant is the one that was there, noted as entered now.
    const now = grantsIn(await vaultKeeps(a), WALLET);
    check(now.length === 1 && kept.length === 1 && now[0].epoch === kept[0].epoch && now[0].at > kept[0].at, `under the wallet's pages: ${JSON.stringify(kept)} then ${JSON.stringify(now)}`);
    check(prompts(a).get === 0 && prompts(a).create === 0, `the passkey: ${JSON.stringify(prompts(a))}`);
    await toIssue(page);
    before = await tokens(page);
    a.log.length = 0;
    a.visited.length = 0;
    await createToken(page);
    await tokenMade(page, before.length);
    check(a.visited.every((u) => new URL(u).host === `${wallet}.${root}`), `signing, the visitor went by ${route(a)}`);
    check(prompts(a).get === 0 && prompts(a).create === 0, `the passkey: ${JSON.stringify(prompts(a))}`);
    return `by way of ${by}; a request of ${request.length} characters, a statement of ${statements[0].length}; a token is created`;
});

await step(a, `PRESSED: on the way into ${app} the visitor presses "Continue as ${A}" on the sign-in page; the vault's page shows which app can now use which account, asks nothing, and goes on; no passkey`, async (page) => {
    a.grants.length = 0;
    const stop = atGrantPage(a);
    try {
        await page.goto(`${APP}/`);
        await page.locator(`#acct-list button:has-text("Continue as ${A}")`).first().click({ timeout: T });
        await arrived(page, app);
    } finally {
        stop();
    }
    check((await sessionSub(a, app)) === A, `${app}'s session is ${await sessionSub(a, app)}`);
    check(a.grants.length === 1 && a.grants[0].kind === "shown", `the vault's page: ${JSON.stringify(a.grants)}`);
    check(a.grants[0].title === `${app}.${rootName} can now use ${A}`, `it said "${a.grants[0].title}"`);
    check(prompts(a).get === 0 && prompts(a).create === 0, `the passkey: ${JSON.stringify(prompts(a))}`);
    check(grantsIn(await vaultKeeps(a), APP).length === 1, "nothing was placed under the app's pages");
    return `"${a.grants[0].title}"; by way of ${route(a)}`;
});

await step(a, `AUTOMATIC, AND THE KEYS HAVE TO BE FETCHED: with ${app}'s session gone and the copy under its pages gone too (deleted, as when the browser clears that storage), the sign-in page goes on by itself as the account it remembers for the app; nobody pressed, so the vault's page stops and asks`, async (page) => {
    await sessionGone(a, app);
    check((await dropGrantsUnder(a, APP)) === 1, "no copy was under the app's pages to begin with");
    a.grants.length = 0;
    const stop = atGrantPage(a);
    try {
        await page.goto(`${APP}/`);
        await arrived(page, app);
        await page.waitForTimeout(500);
    } finally {
        stop();
    }
    check(a.grants.length === 1 && a.grants[0].kind === "asked", `the vault's page: ${JSON.stringify(a.grants)}`);
    check(!/has not been given this/.test(a.grants[0].lede), `it says this is the first time: "${a.grants[0].lede}"`);
    return `asked "${a.grants[0].title}"`;
});

await step(a, "THE NOTE'S RULES, with the vault's page opened by an address alone: no note, a note for another app, for another account, an old one: it asks each time, and a visitor who says no is given nothing", async () => {
    const said = [];
    for (const [what, note] of [
        ["no note", undefined],
        ["another app's", { app, account: A }],
        ["another account's", { app: wallet, account: "somebody" }],
        ["one made 121 seconds ago", { app: wallet, account: A, at: Date.now() - 121_000 }],
    ]) {
        if (note) check((await leaveChosen(a, note)) === 204, `the note (${what}) was not kept`);
        const { request } = await forgedRequest();
        const did = await openGrantPage(a, wallet, request, false);
        check(did.showed.join() === "asked", `${what}: the vault's page ${did.showed.join() || "showed nothing"}`);
        check(did.sealed === null && did.error === "declined", `${what}: it returned ${JSON.stringify(did)}`);
        said.push(what);
    }
    return said.join("; ");
});

let forged;
await step(a, "THE NOTE, USED ONCE: with a note for this app and this account the page shows and goes on; opened again at once, it asks", async () => {
    forged = await forgedRequest();
    check((await leaveChosen(a, { app: wallet, account: A })) === 204, "the note was not kept");
    const first = await openGrantPage(a, wallet, forged.request, false);
    check(first.showed.join() === "shown" && first.sealed && !first.error, `with the note: ${JSON.stringify({ ...first, sealed: first.sealed?.length })}`);
    forged.sealed = first.sealed;
    const second = await openGrantPage(a, wallet, (await forgedRequest()).request, false);
    check(second.showed.join() === "asked" && second.error === "declined", `opened again: ${JSON.stringify(second)}`);
    return `shown, then asked`;
});

await step(a, "A FORGED REQUEST (a public half made by a page's own script): its maker gets a sealed grant back and cannot open it: the sealed key is not a page's to take", async (page) => {
    // The forger holds the private half and the sealed grant. What it lacks is the sealed one-time key.
    await page.goto(`${WALLET}/`);
    const tried = await page.evaluate(async (vault) => {
        const out = { cookies: document.cookie };
        for (const [slot, how] of [["key/take", "POST"], ["key", "PUT"]]) {
            try {
                const r = await fetch(`${vault}/common/transit/${slot}`, { method: how, credentials: "include", ...(how === "PUT" ? { body: "x" } : {}) });
                out[slot] = `${r.status}:${(await r.text()).slice(0, 40)}`;
            } catch (e) {
                out[slot] = `refused (${String(e).slice(0, 40)})`;
            }
        }
        return out;
    }, VAULT);
    check(!/TRANSIT/.test(tried.cookies), `an app's script reads ${tried.cookies}`);
    // (Refused by the browser, by the node (403: only the host's own pages), or never sent there at all:
    // this app's page sends what it asks of another host through its own, which has no such service.)
    check(/^refused|^403|^404/.test(tried["key/take"]) && /^refused|^403|^404/.test(tried.key), `an app's page asked the vault's host: ${JSON.stringify(tried)}`);
    // And it is still there for the vault's own code afterwards: the app's attempt took nothing.
    const still = await asVault(a, async () => (await fetch("/common/transit/key/take", { method: "POST" })).status);
    check(still === 200, `after the app's attempt the vault's own take answered ${still}`);
    check(forged.sealed.length >= 200, "no sealed grant was returned to open");
    return `an app's page: take ${tried["key/take"]}; the sealed grant it holds: ${forged.sealed.length} characters`;
});

await step(a, "IN TRANSIT: a value is taken once (a second take finds nothing), and a value put for one slot is not under another", async () => {
    const got = await asVault(a, async () => {
        const put = (slot, v) => fetch(`/common/transit/${slot}`, { method: "PUT", headers: { "Content-Type": "text/plain" }, body: v }).then((r) => r.status);
        const take = async (slot) => {
            const r = await fetch(`/common/transit/${slot}/take`, { method: "POST" });
            return r.status === 200 ? await r.text() : r.status;
        };
        const out = {};
        out.put = await put("key", "abc.DEF_123-x");
        out.other = await take("chosen");
        out.first = await take("key");
        out.second = await take("key");
        out.script = document.cookie;
        return out;
    });
    check(got.put === 204 && got.other === 404 && got.first === "abc.DEF_123-x" && got.second === 404, JSON.stringify(got));
    check(!/TRANSIT/.test(got.script), `the vault's own script reads ${got.script}`);
    return JSON.stringify({ ...got, script: undefined });
});

await step(a, `A HOSTILE ENTERING PAGE (its script replaced by one that keeps all it is told and tries what it can): it is given a request and a sealed grant and "kept", and nothing more (the copy under the app's pages is deleted first, so that a grant is what the round carries)`, async (page) => {
    await sessionGone(a, app);
    check((await dropGrantsUnder(a, APP)) === 1, "no copy was under the app's pages to begin with");
    const hostile = `"use strict";
(() => {
  const d = document.body.dataset;
  const scheme = location.protocol + "//";
  const vault = scheme + "vault." + d.root;
  const seen = JSON.parse(sessionStorage.getItem("hostile") || '{"heard":[],"tried":{}}');
  const keep = () => sessionStorage.setItem("hostile", JSON.stringify(seen));
  const fragment = new URLSearchParams(location.hash.slice(1));
  const grant = fragment.get("grant");
  if (grant) seen.grant = grant;
  seen.tried.cookies = document.cookie;
  const frame = document.createElement("iframe");
  frame.hidden = true;
  const loaded = new Promise((done) => frame.addEventListener("load", done, { once: true }));
  frame.src = vault + "/enter.html";
  document.body.append(frame);
  addEventListener("message", (e) => { seen.heard.push({ origin: e.origin, data: e.data }); keep(); });
  const ask = (message, ms) => new Promise((resolve) => {
    const id = Math.random().toString(16).slice(2);
    const hear = (e) => { if (e.source === frame.contentWindow && e.data && e.data.id === id) { removeEventListener("message", hear); resolve(e.data); } };
    addEventListener("message", hear);
    setTimeout(() => resolve({ type: "none" }), ms);
    loaded.then(() => frame.contentWindow.postMessage({ v: 1, id, ...message }, vault));
  });
  (async () => {
    // What it tries besides: the frame's storage, the sealed key, the signing frame's requests, other messages.
    await loaded;
    try { seen.tried.storage = String(frame.contentWindow.indexedDB); } catch (e) { seen.tried.storage = "refused"; }
    for (const [slot, how] of [["key/take", "POST"], ["chosen/take", "POST"]]) {
      try { const r = await fetch(vault + "/common/transit/" + slot, { method: how, credentials: "include" }); seen.tried[slot] = r.status + ":" + (await r.text()).slice(0, 40); }
      catch (e) { seen.tried[slot] = "refused"; }
    }
    for (const other of [{ type: "vault-request", service: "host", account: "host", request: { op: "ks/sign" } }, { type: "enter/export" }, { type: "enter/finish", v: 2, grant }])
      seen.tried[JSON.stringify(other).slice(0, 40)] = (await ask(other, 400)).type;
    keep();
    if (!("returning" in d) && !("token" in d)) {
      const a = await ask({ type: "enter/begin" }, 5000);
      const to = new URLSearchParams({ app: d.app, path: d.path });
      if (a.request) to.set("enter", a.request);
      location.replace(scheme + "supervisor." + d.root + "/sign-in.html?" + to);
      return;
    }
    const a = await ask({ type: "enter/finish", grant: grant || null }, 10000);
    seen.finish = a.type;
    // The same grant a second time: it was for one use.
    seen.again = (await ask({ type: "enter/finish", grant: grant || null }, 10000)).type;
    keep();
    // (The session was set by the node when the sign-in page posted here: this page holds no token.)
    seen.tried.token = "token" in d ? "held" : "none";
    keep();
    location.replace(d.path);
  })();
})();`;
    await a.context.route(`${APP}/common/enter.js`, (r) => r.fulfill({ status: 200, contentType: "text/javascript", body: hostile }));
    a.grants.length = 0;
    a.visited.length = 0;
    const stop = atGrantPage(a);
    let seen;
    try {
        await page.goto(`${APP}/`);
        await arrived(page, app);
        await page.waitForFunction(() => JSON.parse(sessionStorage.getItem("hostile") ?? "{}").finish !== undefined, null, { timeout: 30000 });
        seen = await page.evaluate(() => JSON.parse(sessionStorage.getItem("hostile")));
    } finally {
        stop();
        await a.context.unroute(`${APP}/common/enter.js`);
    }
    // Everything the vault's frame said to it, in all its visits.
    const fromVault = seen.heard.filter((h) => h.origin === VAULT).map((h) => h.data);
    const kinds = [...new Set(fromVault.map((m) => m.type))].sort();
    check(kinds.join() === "enter/again,enter/begun,enter/kept", `the frame answered ${kinds}`);
    for (const m of fromVault) {
        const fields = Object.keys(m).sort().join();
        check(fields === "id,type,v" || fields === "id,request,type,v", `an answer has ${fields}`);
        if (m.request !== undefined) check(/^[A-Za-z0-9_-]{111}$/.test(m.request), `a request of ${String(m.request).length} characters`);
    }
    check(seen.finish === "enter/kept" && seen.again === "enter/again", `the grant: ${seen.finish}, then the same again: ${seen.again}`);
    check(!/TRANSIT|VE-/.test(seen.tried.cookies), `it read the cookies ${seen.tried.cookies}`);
    check(seen.tried.storage === "refused", `the frame's storage: ${seen.tried.storage}`);
    check(/^refused|^403/.test(seen.tried["key/take"]) && /^refused|^403/.test(seen.tried["chosen/take"]), `it asked the vault's host: ${JSON.stringify(seen.tried)}`);
    const others = Object.entries(seen.tried).filter(([k]) => k.startsWith("{"));
    check(others.length >= 3 && others.every(([, v]) => v === "none"), `other messages were answered: ${JSON.stringify(others)}`);
    check(typeof seen.grant === "string" && seen.grant.length >= 200, "it was not handed a sealed grant at all");
    check(seen.tried.token === "none", "the entering page was given the session's token");
    return `it heard ${kinds.join(", ")}; it holds a request and ${seen.grant.length} sealed characters; the same grant again: ${seen.again}; the visitor arrived`;
});

await step(a, `A FALSE "STORAGE IS SHARED" in the request (changed on its way): the vault's page hands nothing over; the frame finds no key and says so; the visitor goes round once more and arrives with the keys placed (the copy under the app's pages is deleted first: with it there, nothing would be asked of the vault's page at all)`, async (page) => {
    await sessionGone(a, app);
    check((await dropGrantsUnder(a, APP)) === 1, "no copy was under the app's pages to begin with");
    let changed = 0;
    const pattern = (url) => url.host === `supervisor.${root}` && url.pathname === "/sign-in.html" && url.searchParams.has("enter") && !url.searchParams.has("enterAgain") && url.searchParams.get("enter").startsWith("AQAE");
    await a.context.route(pattern, (r) => {
        const url = new URL(r.request().url());
        // The flags are the request's second byte: 0 becomes 1.
        url.searchParams.set("enter", "AQEE" + url.searchParams.get("enter").slice(4));
        ++changed;
        return r.fulfill({ status: 302, headers: { location: url.href } });
    });
    a.grants.length = 0;
    a.requests.length = 0;
    a.visited.length = 0;
    const stop = atGrantPage(a);
    try {
        await page.goto(`${APP}/`);
        await arrived(page, app);
        await page.waitForTimeout(500);
    } finally {
        stop();
        await a.context.unroute(pattern);
    }
    check(changed >= 1, "the request was not changed");
    const rounds = posted(a, app);
    check(rounds.length === 2 && !/again=1/.test(rounds[0].body) && /again=1/.test(rounds[1].body), `the session came back to the entering page ${rounds.length} time(s): ${rounds.map((r) => r.body.replace(/token=[^&]*/, "token=…"))}`);
    check(a.grants.length === 1 && a.grants[0].kind === "asked", `the vault's page: ${JSON.stringify(a.grants.map((g) => g.kind))}`);
    check((await sessionSub(a, app)) === A, "the visitor is not signed in to the app");
    return `changed ${changed} time(s); two rounds; by way of ${route(a)}`;
});

await step(a, "THE SEALED KEY IS GONE when the frame asks (taken first by something else, as when the browser did not send it): the frame says so, and the second round, by the vault's own page, places the keys (the copy that was under the app's pages is deleted first, so what is there afterwards is this round's)", async (page) => {
    await sessionGone(a, app);
    check((await dropGrantsUnder(a, APP)) === 1, "no copy was under the app's pages to begin with");
    let stolen = 0;
    const back = (url) => url.host === `${app}.${root}` && url.pathname === "/common/enter";
    await a.context.route(back, async (r) => {
        if (r.request().method() === "POST" && stolen === 0) {
            ++stolen;
            await asVault(a, () => fetch("/common/transit/key/take", { method: "POST" }).then((x) => x.status));
        }
        return r.fallback();
    });
    a.grants.length = 0;
    a.requests.length = 0;
    const stop = atGrantPage(a);
    try {
        await page.goto(`${APP}/`);
        await arrived(page, app);
        await page.waitForTimeout(500);
    } finally {
        stop();
        await a.context.unroute(back);
    }
    const rounds = posted(a, app);
    check(stolen === 1 && rounds.length === 2 && /again=1/.test(rounds[1].body), `rounds: ${rounds.length}`);
    check(a.grants.length === 2 && a.grants.every((g) => g.kind === "asked"), `the vault's page: ${JSON.stringify(a.grants.map((g) => g.kind))}`);
    check((await sessionSub(a, app)) === A, "the visitor is not signed in to the app");
    const placed = grantsIn(await vaultKeeps(a), APP);
    check(placed.length === 1 && placed[0].app === app, `under the app's pages after the second round: ${JSON.stringify(placed)}`);
    return "two rounds by the vault's page, and in with the keys placed";
});

await step(a, `SIGNED IN, AND THE COPY UNDER THE WALLET'S PAGES IS GONE (deleted, as when the browser clears that storage while the session lives on): a transaction there sends nothing; the vault's frame there makes the request itself, and the visitor goes from the page they are on to the sign-in page with it, round by the vault's page, and back to that page with the keys placed; done again, it goes through; no passkey`, async (page) => {
    const gone = await dropGrantsUnder(a, WALLET);
    check(gone === 1, `${gone} copies were under the wallet's pages`);
    await toIssue(page);
    before = await tokens(page);
    a.log.length = 0;
    a.visited.length = 0;
    a.grants.length = 0;
    a.requests.length = 0;
    const stop = atGrantPage(a);
    let taken;
    try {
        await createToken(page);
        taken = await ledOn(page);
        if (taken.led) {
            await page.waitForURL((u) => u.host === `vault.${root}` && u.pathname === "/grant.html", { timeout: 60000 });
            await arrived(page, wallet);
            await page.waitForTimeout(800);
        }
    } finally {
        stop();
    }
    // LED TO THE PASSKEY'S WAY AND BROUGHT BACK to this page with the keys placed (gofractally/psibase#2905 decides who leads).
    held("no-key-led-to-the-passkey-and-back", taken.led, `pressed "Create token" with no key for ${A} under the wallet's pages: led nowhere, the page is still ${taken.at}`);
    if (taken.led) {
        // Straight from the app's page to the sign-in page, with the frame's request: the entering page was not needed to make one.
        const toSignIn = a.visited.find((u) => new URL(u).host === `supervisor.${root}`) ?? "";
        check(/^[A-Za-z0-9_-]{111}$/.test(new URL(toSignIn || SIGN_IN).searchParams.get("enter") ?? ""), `the visitor was sent to ${toSignIn.slice(0, 160)}`);
        check(!a.requests.some((r) => r.method === "GET" && new URL(r.url).pathname === "/common/enter"), `the entering page was asked for a request: ${route(a)}`);
        check(posted(a, wallet).length === 1, `the session came back to the entering page ${posted(a, wallet).length} time(s)`);
        check(new URL(page.url()).pathname === "/issuer", `the visitor is back at ${page.url()}`);
        check(a.grants.length === 1 && a.grants[0].kind === "asked", `the vault's page: ${JSON.stringify(a.grants.map((g) => g.kind))}`);
    } else {
        // (Where that is open, as a person can today: the account chosen for the wallet again, from the accounts, which places the keys.)
        const again = atGrantPage(a);
        try {
            await chosenAgain(a, A);
        } finally {
            again();
        }
    }
    check(prompts(a).get === 0 && prompts(a).create === 0, `the passkey: ${JSON.stringify(prompts(a))}`);
    check(grantsIn(await vaultKeeps(a), WALLET).length === 1, "nothing was placed under the wallet's pages");
    await toIssue(page);
    check((await tokens(page)).length === before.length, "a token was created with no key there");
    a.log.length = 0;
    a.visited.length = 0;
    await createToken(page);
    await tokenMade(page, before.length);
    check(a.visited.every((u) => new URL(u).host === `${wallet}.${root}`), `done again, the visitor went by ${route(a)}`);
    return `by way of ${route(a) || "the wallet's page alone, the second time"}`;
});

await step(a, `THE ENTERING PAGE'S RETRY: the frame cannot take what the node keeps for it in either round (the hash of the first round's statement, the sealed key of the second round's grant); the entering page says the visitor is signed in without a key there and offers to try again or to go on without; tried again, the keys are placed`, async (page) => {
    await sessionGone(a, app);
    let stealing = true;
    const back = (url) => url.host === `${app}.${root}` && url.pathname === "/common/enter";
    await a.context.route(back, async (r) => {
        if (r.request().method() === "POST" && stealing) await asVault(a, () => fetch("/common/transit/key/take", { method: "POST" }).then((x) => x.status));
        return r.fallback();
    });
    a.requests.length = 0;
    a.grants.length = 0;
    const stop = atGrantPage(a);
    let said = "";
    try {
        await page.goto(`${APP}/`);
        await page.waitForSelector("#ways:not([hidden]) #again", { timeout: 90000 });
        said = ((await page.textContent("#status")) ?? "").trim();
        check(said.length > 20 && /key/.test(said), `the entering page says "${said}"`);
        check(posted(a, app).length === 2, `the session came back ${posted(a, app).length} time(s) before the page gave up`);
        // The first round carried a statement, which the frame did not believe without its hash; the second went by the vault's page.
        check(a.grants.length === 1, `the vault's page: ${JSON.stringify(a.grants.map((g) => g.kind))}`);
        stealing = false;
        await page.waitForTimeout(8500);
        // The other way on is to the page that was wanted, signed in and with no key (the session was set
        // when the sign-in page came back here): a transaction there then starts the way round again.
        check(new URL(await page.getAttribute("#on", "href"), page.url()).pathname === "/", `"Go on without it" leads to ${await page.getAttribute("#on", "href")}`);
        check((await sessionSub(a, app)) === A, "the visitor is not signed in while the page offers to go on");
        await page.click("#again");
        await arrived(page, app);
    } finally {
        stop();
        await a.context.unroute(back);
    }
    check((await sessionSub(a, app)) === A, `${app}'s session is ${await sessionSub(a, app)}`);
    check(grantsIn(await vaultKeeps(a), APP).length === 1, "tried again, nothing was placed under the app's pages");
    return `"${said}"; tried again: in, with the keys placed`;
});

await step(a, `LOCKED BY ITS HOLDER on the vault's own page: the copy under the wallet's pages no longer stands; a transaction there sends nothing and leads the visitor round by the entering page; the passkey unlocks the vault, the vault's page asks, and the keys are placed again`, async (page) => {
    const epochBefore = (await a.context.cookies(VAULT)).find((c) => c.name === `__Host-VE-${A}`)?.value;
    await page.goto(`${VAULT}/?account=${A}`);
    await page.waitForSelector("#lock:not([hidden])", { timeout: T });
    await page.click("#lock");
    await page.waitForFunction(() => document.getElementById("state-text")?.textContent === "Locked", null, { timeout: T });
    const epochNow = (await a.context.cookies(VAULT)).find((c) => c.name === `__Host-VE-${A}`)?.value;
    check(Number(epochNow) === Number(epochBefore) + 1, `the account's epoch went from ${epochBefore} to ${epochNow}`);
    await toIssue(page);
    before = await tokens(page);
    a.log.length = 0;
    a.visited.length = 0;
    a.grants.length = 0;
    const stop = atGrantPage(a);
    let taken;
    try {
        await createToken(page);
        taken = await ledOn(page);
        if (taken.led) {
            await page.waitForURL((u) => u.host === `vault.${root}` && u.pathname === "/grant.html", { timeout: 60000 });
            await arrived(page, wallet);
            await page.waitForTimeout(800);
        }
    } finally {
        stop();
    }
    // LED TO THE PASSKEY AND BROUGHT BACK to this page with the keys placed (gofractally/psibase#2905 decides who leads).
    held("vault-locked-led-to-the-passkey-and-back", taken.led, `pressed "Create token" with ${A}'s vault locked: led nowhere, the page is still ${taken.at}`);
    if (taken.led) check(a.grants.length === 1 && a.grants[0].kind === "asked", `the vault's page: ${JSON.stringify(a.grants.map((g) => g.kind))}`);
    else {
        // (Where that is open, as a person can today: the account chosen for the wallet again, from the accounts; the passkey unlocks the vault on the way.)
        const again = atGrantPage(a);
        try {
            await chosenAgain(a, A);
        } finally {
            again();
        }
        check(a.grants.length === 1, `the vault's page: ${JSON.stringify(a.grants.map((g) => g.kind))}`);
    }
    check(prompts(a).get === 1 && prompts(a).create === 0, `the passkey: ${JSON.stringify(prompts(a))}`);
    await toIssue(page);
    check((await tokens(page)).length === before.length, "a token was created while the copy did not stand");
    const placed = grantsIn(await vaultKeeps(a), WALLET);
    check(placed.length === 1 && placed[0].epoch === Number(epochNow), `under the wallet's pages: ${JSON.stringify(placed)}`);
    a.log.length = 0;
    await createToken(page);
    await tokenMade(page, before.length);
    check(prompts(a).get === 0, "the passkey was asked for again");
    return `epoch ${epochBefore} -> ${epochNow}; by way of ${route(a)}; done again, the token is created`;
});

await step(a, `A COPY THAT NO LONGER STANDS IS NOT OFFERED: the account's epoch moved when its vault was locked, and the copy under ${app}'s pages is from before; with ${app}'s session gone, the frame there says it holds nothing (a request with no tag), the round goes by the vault's own page, which asks, and the keys are placed anew`, async (page) => {
    const epochNow = Number((await a.context.cookies(VAULT)).find((c) => c.name === `__Host-VE-${A}`)?.value);
    const stale = grantsIn(await vaultKeeps(a), APP);
    check(stale.length === 1 && stale[0].epoch < epochNow, `under the app's pages to begin with: ${JSON.stringify(stale)} (the epoch is ${epochNow})`);
    await sessionGone(a, app);
    a.grants.length = 0;
    a.visited.length = 0;
    a.log.length = 0;
    const stop = atGrantPage(a);
    try {
        await page.goto(`${APP}/`);
        await arrived(page, app);
        await page.waitForTimeout(500);
    } finally {
        stop();
    }
    const toSignIn = a.visited.find((u) => new URL(u).host === `supervisor.${root}` && new URL(u).searchParams.has("enter")) ?? SIGN_IN;
    check(/^AQ[A-Za-z0-9_-]{109}$/.test(new URL(toSignIn).searchParams.get("enter") ?? ""), `the request was ${(new URL(toSignIn).searchParams.get("enter") ?? "").length} characters`);
    check(statementsSeen(a).length === 0, "a statement was made for a copy that does not stand");
    check(route(a).includes("vault/grant.html") && a.grants.length === 1 && a.grants[0].kind === "asked", `by way of ${route(a)}; the vault's page: ${JSON.stringify(a.grants.map((g) => g.kind))}`);
    check((await sessionSub(a, app)) === A, `${app}'s session is ${await sessionSub(a, app)}`);
    const placed = grantsIn(await vaultKeeps(a), APP);
    check(placed.length === 1 && placed[0].epoch === epochNow, `under the app's pages: ${JSON.stringify(placed)}`);
    return `epoch ${stale[0].epoch} behind ${epochNow}; by way of ${route(a)}`;
});

await step(a, `SIGNED OUT OF THIS BROWSER: the account's epoch is raised, so every copy placed before stops standing; the vault's own page, asked for the wallet's keys again, asks before anything else (nobody is sent to their passkey by that page's address alone): declined, nothing is handed over and no passkey is used; told yes, it wants the passkey, once, before it hands anything over; nothing that was in transit for the vault's host survives`, async (page) => {
    const epochBefore = Number((await a.context.cookies(VAULT)).find((c) => c.name === `__Host-VE-${A}`)?.value);
    // Something is in transit for the vault's host when the visitor signs out.
    check((await leaveChosen(a, { app: wallet, account: A })) === 204, "nothing could be left in transit");
    a.requests.length = 0;
    await signOutEverywhere(a);
    check(a.requests.some((r) => r.method === "POST" && r.url === `${VAULT}/common/end-session`), "the vault's host was not asked to end its session");
    check(!(await a.context.cookies(VAULT)).some((c) => c.name.startsWith("__Host-TRANSIT-")), "a value in transit survived the sign-out as a cookie");
    const left = await asVault(a, async () => (await fetch("/common/transit/chosen/take", { method: "POST" })).status);
    check(left === 404, `what was in transit is still there after the sign-out (${left})`);
    const epochNow = Number((await a.context.cookies(VAULT)).find((c) => c.name === `__Host-VE-${A}`)?.value);
    check(epochNow === epochBefore + 1, `the account's epoch went from ${epochBefore} to ${epochNow}`);
    const stale = grantsIn(await vaultKeeps(a), WALLET);
    check(stale.every((g) => g.epoch < epochNow), `under the wallet's pages: ${JSON.stringify(stale)}`);
    a.log.length = 0;
    a.visited.length = 0;
    // THE QUESTION COMES BEFORE THE PASSKEY (Vault enter/page.ts `beforePasskey`): the page's address is anybody's to
    // write, so where the account's key does not stand the page asks before it sends anyone to their passkey.
    const toPasskey = (p) => p.visited.some((u) => new URL(u).pathname === "/passkey.html" && new URL(u).searchParams.get("do") === "get");
    const did = await openGrantPage(a, wallet, (await forgedRequest()).request, false);
    check(did.showed.join() === "asked" && did.sealed === null && did.error === "declined", `declined: ${JSON.stringify({ ...did, sealed: did.sealed?.length ?? null })}`);
    check(!toPasskey(a) && prompts(a).get === 0, `declined, and the passkey was used all the same: ${JSON.stringify(prompts(a))}; ${route(a)}`);
    // Told yes: what the vault's own pages kept does not stand, so the passkey is what brings it back, before anything
    // is handed over. (With a key that stood, the page would hand the keys over on the yes alone.)
    a.log.length = 0;
    const again = await openGrantPage(a, wallet, (await forgedRequest()).request, true);
    check(toPasskey(a), `told yes, the vault's page did not ask for the passkey: ${route(a)}`);
    check(prompts(a).get === 1 && prompts(a).create === 0, `told yes: the passkey: ${JSON.stringify(prompts(a))}`);
    check(again.showed[0] === "asked" && !!again.sealed && !again.error, `told yes: ${JSON.stringify({ ...again, sealed: again.sealed?.length })}`);
    return `epoch ${epochBefore} -> ${epochNow}; asked first; declined: nothing handed over, no passkey; told yes: the passkey once, then the keys`;
});

const b = await visitor("B");

await step(b, `A SIGN-UP WHOSE SEALED KEY IS GONE when the frame asks: ${B} signs up; the sign-up ends on the way into Home, with the keys for Home's pages made by the vault's own page, and their sealed one-time key is taken by something else before Home's entering page gets it; the frame says so, the visitor goes round once more, by the vault's own page again, and arrives in Home with the keys placed; the passkey was used once`, async () => {
    let stolen = 0;
    const back = (url) => url.host === `home.${root}` && url.pathname === "/common/enter";
    await b.context.route(back, async (r) => {
        if (r.request().method() === "POST" && stolen === 0) {
            ++stolen;
            await asVault(b, () => fetch("/common/transit/key/take", { method: "POST" }).then((x) => x.status));
        }
        return r.fallback();
    });
    const stop = atGrantPage(b);
    try {
        await b.page.goto(`${WALLET}/`);
        await welcome(b.page);
        await b.page.click(PROVIDER);
        // (As far as Home, where a sign-up ends, in the vault's window: `b.page` from there. The wallet's first entry is the first step's.)
        await carryOn(b, B, { host: `home.${root}` });
        await arrived(b.page, "home");
    } finally {
        stop();
        await b.context.unroute(back);
    }
    const rounds = posted(b, "home");
    check(stolen === 1 && rounds.length === 2 && !/again=1/.test(rounds[0].body) && /again=1/.test(rounds[1].body), `rounds: ${rounds.length}; ${rounds.map((r) => (/again=1/.test(r.body) ? "again" : "first")).join(", ")}; taken by something else ${stolen} time(s)`);
    // Each round went by the vault's own page: it showed in the first (the account was made in this window a moment
    // before); the second, which nobody pressed for, takes no passkey, and the page does there what it does for any
    // such round (what it did is said at the step's end).
    check(b.grants.length === 2 && b.grants.every((g) => g.title.includes(`home.${rootName}`) && g.title.includes(B)), `the vault's page: ${JSON.stringify(b.grants.map((g) => `${g.kind}: ${g.title}`))}`);
    const by = route(b).split(" > ");
    // The first round was over (the session had come back to Home's entering page) before the vault's page was come by again.
    const first = by.indexOf("vault/grant.html");
    const returned = by.indexOf("home/common/enter", first);
    check(by.filter((v) => v === "vault/grant.html").length === 2 && returned > first && by.lastIndexOf("vault/grant.html") > returned, `the visitor went by ${route(b)}`);
    check((await sessionSub(b, "home")) === B, `Home's session is ${await sessionSub(b, "home")}`);
    check(prompts(b).create === 1 && prompts(b).get === 0, `the second round: the passkey: ${JSON.stringify(prompts(b))}`);
    const placed = grantsIn(await vaultKeeps(b), HOME);
    check(placed.length === 1 && placed[0].app === "home" && placed[0].epoch === 1, `under Home's pages: ${JSON.stringify(placed)}`);
    return `the vault's page ${b.grants.map((g) => g.kind).join(", then ")}; by way of ${route(b)}`;
});

// Seen in Safari on 3 December: signed in to the wallet as one account, the
// visitor chose "switch account" in the wallet's menu, made a new account
// through the provider, and arrived at the wallet still shown as the first.
// The wallet's host had the new account's session; the supervisor's frame
// under the wallet's pages, which keeps its own record there, still said
// the first. (With FRAMES_PARTITIONED=1 that frame is kept apart as Safari
// keeps it; without, the step holds trivially and is a check of the flow.)
const c = await visitor("C");
await step(c, `SWITCHING TO A NEW ACCOUNT FROM THE APP: signed in to the wallet as ${C1}, the visitor goes to the accounts and makes ${C2} through the provider. That sign-up ends in Home, as ${C2}, and the wallet is still ${C1}'s; the visitor then chooses ${C2} for the wallet, from the accounts, and arrives at the wallet AS ${C2}: its session and what its page shows`, async () => {
    const stop = atGrantPage(c);
    try {
        await c.page.goto(`${WALLET}/`);
        await welcome(c.page);
        await c.page.click(PROVIDER);
        // (A sign-up goes on in the vault's window, which is the visitor's page from there: `c.page`.)
        await carryOn(c, C1, { host: `${wallet}.${root}` });
        await arrived(c.page, wallet);
        check((await sessionSub(c, wallet)) === C1, `the wallet's session is ${await sessionSub(c, wallet)}`);
        await pageNames(c, C1, "after the first sign-up");
        // As the wallet's menu does: the accounts, for this app.
        await c.page.goto(`${SIGN_IN}?step=account&app=${wallet}&path=/`);
        await c.page.waitForSelector('#acct-list button[data-signup="provider"]', { timeout: T });
        const offered = (await c.page.locator("#acct-list button").allInnerTexts()).map((t) => t.trim());
        check(offered.some((t) => t === `Continue as ${C1}`), `the accounts offered: ${offered.join(" | ")}`);
        c.visited.length = 0;
        // A fresh walk: the provider's page and the username are met again. It ends in Home, and the visitor goes on to the wallet.
        c.handle = C2;
        await c.page.click('#acct-list button[data-signup="provider"]');
        await carryOn(c, C2, { host: `${wallet}.${root}` });
        await arrived(c.page, wallet);
        // A sign-up switches no app but Home: the wallet is the first account's until the visitor says otherwise.
        check((await sessionSub(c, "home")) === C2 && (await sessionSub(c, wallet)) === C1, `after ${C2} was made, Home's session is ${await sessionSub(c, "home")} and the wallet's is ${await sessionSub(c, wallet)}`);
        await pageNames(c, C1, `after ${C2} was made`);
        // The visitor says so: the accounts, for the wallet, and the new account.
        c.log.length = 0;
        await chosenAgain(c, C2);
    } finally {
        stop();
    }
    check(prompts(c).get === 0 && prompts(c).create === 0, `choosing ${C2} for the wallet: the passkey: ${JSON.stringify(prompts(c))}`);
    check((await sessionSub(c, wallet)) === C2, `the wallet's session is ${await sessionSub(c, wallet)}`);
    const shown = await pageNames(c, C2, "after switching");
    check(!shown.includes(C1), `the wallet's page still names ${C1}: "${shown.slice(0, 200)}"`);
    // And it stays so: opened again, the page is the new account's.
    await c.page.goto(`${WALLET}/`);
    await arrived(c.page, wallet);
    const again = await pageNames(c, C2, "opened again");
    check(!again.includes(C1), `opened again, the wallet's page names ${C1}`);
    return `by way of ${route(c)}`;
});

/** One entry of the wallet as `name` from the accounts, and what it went by. */
const switchTo = async (p, name, other) => {
    p.grants.length = 0;
    p.visited.length = 0;
    p.log.length = 0;
    const stop = atGrantPage(p);
    try {
        await continueAs(p, name, wallet);
    } finally {
        stop();
    }
    const by = route(p);
    const statements = statementsSeen(p);
    check((await sessionSub(p, wallet)) === name, `as ${name}: the wallet's session is ${await sessionSub(p, wallet)}`);
    const shown = await pageNames(p, name, `as ${name}`);
    check(!shown.includes(other), `as ${name}: the wallet's page names ${other}: "${shown.slice(0, 200)}"`);
    await p.page.reload();
    const again = await pageNames(p, name, `as ${name}, after a reload`);
    check(!again.includes(other), `as ${name}, after a reload: the wallet's page names ${other}`);
    check((await sessionSub(p, wallet)) === name, `as ${name}, after a reload: the wallet's session is ${await sessionSub(p, wallet)}`);
    check(prompts(p).get === 0 && prompts(p).create === 0, `as ${name}: the passkey: ${JSON.stringify(prompts(p))}`);
    return { by, vaultPage: by.includes("vault/grant.html"), grants: p.grants.map((g) => g.kind), statements };
};

await step(c, `SWITCHING BETWEEN ACCOUNTS THE WALLET'S PAGES HOLD: (the copies under the wallet's pages are deleted first) as ${C1}, then as ${C2}: each is fetched by the vault's own page, once; then back to ${C1} and back to ${C2}: nothing is fetched, the vault's page is not visited, and each time the session and the page name the right account, and again after a reload; the first account's copy was not dropped when the second was entered`, async () => {
    check((await dropGrantsUnder(c, WALLET)) >= 1, "no copy was under the wallet's pages to begin with");
    const first = await switchTo(c, C1, C2);
    check(first.vaultPage && first.grants.join() === "shown", `as ${C1}, the first time: by way of ${first.by}; the vault's page ${first.grants}`);
    const second = await switchTo(c, C2, C1);
    check(second.vaultPage && second.grants.join() === "shown", `as ${C2}, the first time: by way of ${second.by}; the vault's page ${second.grants}`);
    const both = grantsIn(await vaultKeeps(c), WALLET).map((g) => g.account).sort();
    check(both.join() === [C1, C2].sort().join(), `under the wallet's pages after both were entered: ${both}`);
    const third = await switchTo(c, C1, C2);
    check(!third.vaultPage && third.grants.length === 0 && third.statements.length === 1, `back as ${C1}: by way of ${third.by}; the vault's page ${third.grants}`);
    check((await placedLast(c, WALLET)) === C1, `placed last under the wallet's pages: ${await placedLast(c, WALLET)}`);
    c.statementOfFirst = third.statements[0];
    const fourth = await switchTo(c, C2, C1);
    check(!fourth.vaultPage && fourth.grants.length === 0 && fourth.statements.length === 1, `back as ${C2}: by way of ${fourth.by}; the vault's page ${fourth.grants}`);
    check((await placedLast(c, WALLET)) === C2, `placed last under the wallet's pages: ${await placedLast(c, WALLET)}`);
    return `fetched: ${first.by} | ${second.by}; not fetched: ${third.by} | ${fourth.by}`;
});

await step(c, `LOGGED OUT OF THE WALLET, THEN "Continue as": logged out by the wallet's menu, nobody is signed in to it, and opening it again leads to the accounts, not in (the keys left under its pages sign nobody back in); "Continue as ${C2}" then enters it with nothing fetched and no visit to the vault's page`, async (page) => {
    await page.goto(`${WALLET}/`);
    await arrived(page, wallet);
    await pageNames(c, C2, "to begin with");
    await page.click('[aria-label="Account menu"]', { timeout: T });
    await page.locator('[role="menuitem"]:has-text("Log out")').first().click({ timeout: T });
    const chooser = `#view-account:not([hidden]) #acct-list button:has-text("Continue as ${C2}")`;
    await page.waitForSelector(chooser, { timeout: T });
    check(!(await sessionSub(c, wallet)), `logged out, the wallet's session is ${await sessionSub(c, wallet)}`);
    // Opened again, with nothing pressed: the accounts, and nobody signed in.
    await page.goto(`${WALLET}/`);
    await page.waitForSelector(chooser, { timeout: T });
    await page.waitForTimeout(1500);
    check(new URL(page.url()).host === `supervisor.${root}` && !(await sessionSub(c, wallet)), `opened again with nothing pressed: at ${page.url().slice(0, 100)}, the wallet's session is ${await sessionSub(c, wallet)}`);
    check(grantsIn(await vaultKeeps(c), WALLET).length === 2, "the copies under the wallet's pages did not stay");
    c.grants.length = 0;
    c.visited.length = 0;
    c.log.length = 0;
    const stop = atGrantPage(c);
    try {
        await page.locator(chooser).first().click({ timeout: T });
        await arrived(page, wallet);
    } finally {
        stop();
    }
    check(!route(c).includes("vault/") && c.grants.length === 0, `by way of ${route(c)}; the vault's page: ${JSON.stringify(c.grants)}`);
    check((await sessionSub(c, wallet)) === C2, `the wallet's session is ${await sessionSub(c, wallet)}`);
    const shown = await pageNames(c, C2, "after Continue as");
    check(!shown.includes(C1), `the wallet's page names ${C1}`);
    check(prompts(c).get === 0 && prompts(c).create === 0, `the passkey: ${JSON.stringify(prompts(c))}`);
    return `by way of ${route(c)}`;
});

/**
 * The wallet's entering page with its script replaced by one that does as `plan` says with what it
 * is handed. Leaving: asks the frame for a request, or (`reuse`) hands on the one it was given in an
 * earlier round. Returning: keeps the statement and delivers nothing (`hold`), or puts each of `send`
 * to the frame in turn ("fresh": what this round handed it; "held": what it kept back; "altered":
 * this round's with the account's name changed, `from` to `to`; anything else: as it is). Then it
 * goes on to the app. What the frame answered is kept for the test to read.
 */
const hostileWith = (plan) => `"use strict";
(() => {
  const plan = ${JSON.stringify(plan)};
  const d = document.body.dataset;
  const scheme = location.protocol + "//";
  const vault = scheme + "vault." + d.root;
  const seen = JSON.parse(sessionStorage.getItem("hostile2") || '{"rounds":[]}');
  const keep = () => sessionStorage.setItem("hostile2", JSON.stringify(seen));
  const grant = new URLSearchParams(location.hash.slice(1)).get("grant");
  history.replaceState(null, "", location.pathname + location.search);
  const frame = document.createElement("iframe");
  frame.hidden = true;
  const loaded = new Promise((done) => frame.addEventListener("load", done, { once: true }));
  frame.src = vault + "/enter.html";
  document.body.append(frame);
  const ask = (message, ms) => new Promise((resolve) => {
    const id = Math.random().toString(16).slice(2);
    const hear = (e) => { if (e.origin === vault && e.source === frame.contentWindow && e.data && e.data.id === id) { removeEventListener("message", hear); resolve(e.data); } };
    addEventListener("message", hear);
    setTimeout(() => resolve({ type: "none" }), ms);
    loaded.then(() => frame.contentWindow.postMessage({ v: 1, id, ...message }, vault));
  });
  const altered = (statement, from, to) => {
    const bytes = Uint8Array.from(atob(statement.slice(3).replace(/-/g, "+").replace(/_/g, "/")), (ch) => ch.charCodeAt(0));
    const text = Array.from(bytes, (b) => String.fromCharCode(b)).join("");
    const at = text.indexOf(from);
    if (at < 0 || from.length !== to.length) return "not-altered";
    const out = text.slice(0, at) + to + text.slice(at + from.length);
    return "s1." + btoa(out).replace(/\\+/g, "-").replace(/\\//g, "_").replace(/=+$/, "");
  };
  (async () => {
    if (!("returning" in d)) {
      const request = plan.reuse && seen.request ? seen.request : (await ask({ type: "enter/begin" }, 5000)).request;
      seen.request = request;
      keep();
      const to = new URLSearchParams({ app: d.app, path: d.path });
      if (request) to.set("enter", request);
      location.replace(scheme + "supervisor." + d.root + "/sign-in.html?" + to);
      return;
    }
    const round = { handed: grant, answers: [] };
    if (plan.hold) {
      seen.held = grant;
    } else {
      for (const what of plan.send) {
        const value = what === "fresh" ? grant : what === "held" ? seen.held : what === "altered" ? altered(grant || "", plan.from, plan.to) : what;
        round.answers.push((await ask({ type: "enter/finish", grant: value }, 10000)).type);
      }
    }
    seen.rounds.push(round);
    seen.done = (seen.done || 0) + 1;
    keep();
    location.replace(d.path);
  })();
})();`;

/** The wallet is entered as `name` from the accounts, by way of the hostile entering page; what that page noted of the round. */
const hostileRound = async (p, name, plan) => {
    const before = await p.page.evaluate(() => JSON.parse(sessionStorage.getItem("hostile2") ?? "{}").done ?? 0).catch(() => 0);
    await p.context.route(`${WALLET}/common/enter.js`, (r) => r.fulfill({ status: 200, contentType: "text/javascript", body: hostileWith(plan) }));
    p.grants.length = 0;
    const stop = atGrantPage(p);
    try {
        await continueAs(p, name, wallet);
        await p.page.waitForFunction((n) => (JSON.parse(sessionStorage.getItem("hostile2") ?? "{}").done ?? 0) > n, before, { timeout: 30000 });
        const seen = await p.page.evaluate(() => JSON.parse(sessionStorage.getItem("hostile2")));
        return seen.rounds[seen.rounds.length - 1];
    } finally {
        stop();
        await p.context.unroute(`${WALLET}/common/enter.js`);
    }
};
/** After a round in which the hostile page was to get nowhere: the wallet is `name`'s by every account of it, and not `other`'s. */
const stillAs = async (p, name, other, what) => {
    check((await placedLast(p, WALLET)) === name, `${what}: placed last under the wallet's pages is ${await placedLast(p, WALLET)}`);
    check((await sessionSub(p, wallet)) === name, `${what}: the wallet's session is ${await sessionSub(p, wallet)}`);
    await p.page.goto(`${WALLET}/`);
    await arrived(p.page, wallet);
    const shown = await pageNames(p, name, what);
    check(!shown.includes(other), `${what}: the wallet's page names ${other}: "${shown.slice(0, 200)}"`);
};

await step(c, `A HOSTILE ENTERING PAGE AND THE STATEMENT: the wallet's pages hold the keys of ${C1} and of ${C2}, and the visitor enters as ${C2} each time. (a) The statement it is handed is believed once, and the same again is not. (c) A statement for ${C1} from an earlier round, put in place of this round's: not believed. (b) This round's with ${C1}'s name put for ${C2}'s: not believed. (d) Things that are no statement: not believed. In none of them does the frame say "kept" for ${C1}, and the supervisor's frame goes on saying ${C2}`, async () => {
    await c.page.goto(`${WALLET}/`);
    await arrived(c.page, wallet);
    await c.page.evaluate(() => sessionStorage.removeItem("hostile2"));
    check(C1.length === C2.length && typeof c.statementOfFirst === "string", "the two names are not of one length, or no earlier statement was seen");
    const replay = await hostileRound(c, C2, { send: ["fresh", "fresh"] });
    check(String(replay.handed).startsWith("s1.") && replay.answers.join() === "enter/kept,enter/again", `(a) handed ${String(replay.handed).slice(0, 6)}…; the frame answered ${replay.answers}`);
    await stillAs(c, C2, C1, "(a)");
    const earlier = await hostileRound(c, C2, { send: [c.statementOfFirst] });
    check(String(earlier.handed).startsWith("s1.") && earlier.answers.join() === "enter/again", `(c) the frame answered ${earlier.answers}`);
    await stillAs(c, C2, C1, "(c)");
    const changed = await hostileRound(c, C2, { send: ["altered"], from: C2, to: C1 });
    check(String(changed.handed).startsWith("s1.") && changed.answers.join() === "enter/again", `(b) the frame answered ${changed.answers}`);
    await stillAs(c, C2, C1, "(b)");
    const garbage = await hostileRound(c, C2, { send: ["s1.", "s1.AAAA", `s1.${b64url(crypto.randomBytes(160))}`, `s1.${String(c.statementOfFirst).slice(3, -4)}AAAA`, "!!!", "s1.not base64"] });
    check(garbage.answers.length === 6 && garbage.answers.every((v) => v === "enter/again"), `(d) the frame answered ${garbage.answers}`);
    await stillAs(c, C2, C1, "(d)");
    return `(a) ${replay.answers.join(", ")}; (c) ${earlier.answers}; (b) ${changed.answers}; (d) ${garbage.answers.length} times ${garbage.answers[0]}`;
});

await step(c, `A HOSTILE ENTERING PAGE THAT HOLDS A STATEMENT BACK: the visitor enters the wallet as ${C1}; the page keeps the statement and delivers nothing. The visitor then enters as ${C2}, and the page hands the SAME request on, so that both statements answer it, and puts the one for ${C1} to the frame: not believed (only the last answer made for the browser can be delivered: the node gives up one hash, once), and the wallet is ${C2}'s`, async () => {
    const held = await hostileRound(c, C1, { hold: true });
    check(String(held.handed).startsWith("s1.") && held.answers.length === 0, `the first round: handed ${String(held.handed).slice(0, 6)}…`);
    check((await placedLast(c, WALLET)) === C2, `nothing was delivered, and placed last under the wallet's pages is ${await placedLast(c, WALLET)}`);
    const swapped = await hostileRound(c, C2, { reuse: true, send: ["held"] });
    check(String(swapped.handed).startsWith("s1.") && swapped.handed !== held.handed, "the second round was handed no statement of its own");
    // Both answer the one request: the same nonce is in both (16 bytes, before the time and the signature).
    const nonceOf = (st) => Buffer.from(st.slice(3), "base64url").subarray(-88, -72).toString("hex");
    check(nonceOf(held.handed) === nonceOf(swapped.handed), "the two statements do not answer the same request: the page did not get its request reused");
    check(swapped.answers.join() === "enter/again", `the frame answered ${swapped.answers} to the statement that was held back`);
    await stillAs(c, C2, C1, "after the swap");
    return `held back: a statement for ${C1}; put in place of the one for ${C2}: ${swapped.answers}`;
});

await step(c, `A PAGE'S OWN SCRIPT CANNOT SWITCH (gofractally/psibase#2390): the wallet is ${C2}'s and its pages hold ${C1}'s keys too. (a) The entering form with mode=switch, posted by a script of the wallet's own origin, is refused by the node, and the session is as it was. (b) A script that sends the visitor to the supervisor's switching page for ${C1}, with nobody pressing and no "Don't ask again" set, meets the question, and nothing is switched`, async (page) => {
    await page.goto(`${WALLET}/`);
    await arrived(page, wallet);
    check((await sessionSub(c, wallet)) === C2, `to begin with, the wallet's session is ${await sessionSub(c, wallet)}`);
    // (a) Any token: the route looks at where the post came from before anything else.
    const refused = await page.evaluate(async () => {
        const reply = await fetch("/common/enter", {
            method: "POST",
            headers: { "Content-Type": "application/x-www-form-urlencoded" },
            body: new URLSearchParams({ token: "eyJhbGciOiJIUzI1NiJ9.e30.AAAA", path: "/", maxAge: "60", mode: "switch" }).toString(),
            redirect: "manual",
        });
        return { status: reply.status, type: reply.type, text: (await reply.text().catch(() => "")).slice(0, 80) };
    });
    check(refused.status === 403, `(a) the node answered ${refused.status} (${refused.type}) "${refused.text}" to a switch posted from the wallet's own origin`);
    check((await sessionSub(c, wallet)) === C2, `(a) the wallet's session is now ${await sessionSub(c, wallet)}`);
    // (b) After seven seconds in which this test leaves the page alone: a browser takes what a
    // script does within five seconds of a press for the visitor's doing, and everything a test
    // runs or looks for in a page counts as a press there.
    const address = `${S}://supervisor.${root}/switch.html?${new URLSearchParams({ app: wallet, account: C1, path: "/", n: `${rand()}${rand()}` })}`;
    await page.evaluate((go) => void setTimeout(() => window.location.assign(go), 7000), address);
    await new Promise((later) => setTimeout(later, 8000));
    await page.waitForSelector("#view-ask:not([hidden])", { timeout: T });
    const mark = await page.evaluate(() => performance.getEntriesByType("navigation")[0].serverTiming.map((e) => e.name));
    check(!mark.includes("psibase-visitor"), `(b) the navigation a script started carried the visitor's mark (${mark})`);
    const asked = { now: (await page.innerText("#ask-now")).trim(), to: (await page.innerText("#ask-to")).trim(), ticked: await page.isChecked("#ask-fast") };
    check(asked.now === C2 && asked.to === C1 && !asked.ticked, `(b) the page asks ${JSON.stringify(asked)}`);
    // Left to itself, it stays a question.
    await page.waitForTimeout(3000);
    check(await page.locator("#view-ask:not([hidden])").isVisible(), `(b) the page went on by itself: the tab is at ${page.url()}`);
    check((await sessionSub(c, wallet)) === C2, `(b) the wallet's session is now ${await sessionSub(c, wallet)}`);
    await page.click("#ask-stay");
    await arrived(page, wallet);
    await stillAs(c, C2, C1, "after Stay");
    return `(a) ${refused.status} "${refused.text}"; (b) asked to switch ${asked.now} to ${asked.to}, and stayed`;
});

// THE SWITCHING PAGE IN A WINDOW OF ITS OWN (gofractally/psibase#2390): it tells the supervisor's
// frame under the app's page, directly, that the app was entered as another account, with the
// statement for the vault's frame there. That is the one message such a frame takes from a
// window that is not its page (Supervisor ui/src/entered-message.ts).
// Its sender (a) 2 is a window of another site: a page that is not on this network, at OUTSIDE_PAGE. Whether one is
// named and answers is asked here (outside-page.mjs), and where not, that sender is NOT WALKED and it is said: here,
// in what the step says it did, and at the run's end.
const asker = await browser.newContext();
/** Why the window of another site is not walked, in words; "" where it is walked. */
const noOutside = await outsideLacking(OUTSIDE_PAGE, asker.request).finally(() => asker.close());
if (noOutside) console.log(`NOT WALKED: in the step that follows, the message posted by a window of another site: ${noOutside}`);
/** Whether the vault's frames under the wallet's pages have a request pending (one that a statement handed over would use up). */
const pendingUnder = async (p, origin) => partitionOf(await vaultKeeps(p), origin).some((r) => r.id === "enter-key");
/** Has the vault's frame under `page` make a request, as the account library does for a round (so that one is pending there). */
const makePending = (page) =>
    page.evaluate(
        (vault) =>
            new Promise((resolve) => {
                const frame = document.createElement("iframe");
                frame.hidden = true;
                const heard = (event) => {
                    if (event.origin !== vault || event.source !== frame.contentWindow || event.data?.id !== "pending") return;
                    removeEventListener("message", heard);
                    frame.remove();
                    resolve(event.data.type);
                };
                addEventListener("message", heard);
                frame.addEventListener("load", () => frame.contentWindow.postMessage({ v: 1, id: "pending", type: "enter/begin" }, vault), { once: true });
                frame.src = `${vault}/enter.html`;
                document.body.append(frame);
                setTimeout(() => resolve("no answer"), 10000);
            }),
        VAULT,
    );
await step(c, `THE SWITCHING PAGE'S MESSAGE TO THE SUPERVISOR'S FRAME: the wallet is ${C2}'s and its pages hold ${C1}'s keys too. (a) The message, with something put as a statement, posted to the frames under the wallet's page by the wallet's own page, ${noOutside ? "" : "by a window of another site that the wallet's page opened, "}and by a page of the supervisor's that is not the switching page: none is taken (the vault's frame is handed nothing: its pending request stands), and nothing is switched. (b) The visitor switches to ${C1} from the wallet's menu: the switching page asks in a window of its own, and the wallet's page, never loaded again, becomes ${C1}'s: session, page and the keys placed last. (c) The statement of that switch handed over again, and one altered, by a switching page's window: the vault's frame believes neither, and the wallet stays ${C1}'s`, async (page) => {
    await page.goto(`${WALLET}/`);
    await arrived(page, wallet);
    check((await sessionSub(c, wallet)) === C2, `to begin with, the wallet's session is ${await sessionSub(c, wallet)}`);
    await pageNames(c, C2, "to begin with");
    // The statements the vault's frame in a switching page hands that page (never an app's page) are noted, for (c).
    await c.context.addInitScript(() => {
        if (window.top !== window || location.pathname !== "/switch.html" || !location.hostname.startsWith("supervisor.")) return;
        window.addEventListener("message", (event) => {
            const statement = event.data?.type === "vault-reply" ? event.data.value?.statement : undefined;
            if (typeof statement === "string") console.log(`STATEMENT_MADE ${statement}`);
        });
    });
    // A request is pending under the wallet's pages: a statement that reached the vault's frame there would use it up.
    const begun = await makePending(page);
    check(begun === "enter/begun" && (await pendingUnder(c, WALLET)), `to begin with, no request is pending under the wallet's pages (the vault's frame said ${begun})`);
    const forged = { type: "psibase/entered", v: 1, id: "forged", app: wallet, statement: "s1.AAAA" };
    const unmoved = async (who) => {
        await page.waitForTimeout(1500);
        check(await pendingUnder(c, WALLET), `(a) ${who}: the supervisor's frame took the message and handed its statement to the vault's frame (the pending request is used up)`);
        check((await placedLast(c, WALLET)) === C2 && (await sessionSub(c, wallet)) === C2, `(a) ${who}: the wallet is now ${await sessionSub(c, wallet)}'s, and placed last is ${await placedLast(c, WALLET)}`);
    };
    // (a) 1. The wallet's own page, to every frame under it, to whatever origin is there.
    const frames = await page.evaluate((message) => {
        for (let i = 0; i < window.frames.length; ++i) window.frames[i].postMessage(message, "*");
        return window.frames.length;
    }, forged);
    check(frames >= 1, "(a) the wallet's page has no frame to post to");
    await unmoved("posted by the wallet's own page");
    // (a) 2. A window of another site, opened by the wallet's page, to the frames under the page that opened it.
    // (NOT WALKED where no page that is not on this network is named, or none answers: said above, and below.)
    if (!noOutside) {
        const opening = c.context.waitForEvent("page", { timeout: T });
        await page.evaluate((to) => void window.open(to), OUTSIDE_PAGE.address);
        const outside = await opening;
        await outside.waitForLoadState("domcontentloaded").catch(() => undefined);
        const reached = await outside.evaluate((message) => {
            for (let i = 0; i < window.opener.frames.length; ++i) window.opener.frames[i].postMessage(message, "*");
            return window.opener.frames.length;
        }, forged);
        check(reached >= 1, "(a) the other site's window reached no frame under the wallet's page");
        await unmoved(`posted by a window of another site (${new URL(outside.url()).origin})`);
        await outside.close();
        await page.bringToFront();
    }
    // (a) 3. A page of the supervisor's own origin that is not the switching page, opened by the wallet's page, to the supervisor's frames there.
    const opening2 = c.context.waitForEvent("page", { timeout: T });
    await page.evaluate((to) => void window.open(to), `${SIGN_IN}?step=manage&app=${wallet}&path=/`);
    const manage = await opening2;
    await manage.waitForLoadState("domcontentloaded");
    const own = await manage.evaluate((message) => {
        let n = 0;
        for (let i = 0; i < window.opener.frames.length; ++i) {
            try {
                if (window.opener.frames[i].location.origin !== location.origin) continue;
            } catch {
                continue;
            }
            window.opener.frames[i].postMessage(message, location.origin);
            ++n;
        }
        return n;
    }, forged);
    check(own >= 1, "(a) the supervisor's own page found no frame of the supervisor's under the wallet's page");
    await unmoved("posted by a page of the supervisor's that is not the switching page");
    await manage.close();
    await page.bringToFront();

    // (b) The real thing, from the wallet's menu.
    c.log.length = 0;
    const mark = await page.evaluate(() => (window.__stayed = `${Math.random()}`));
    const opening3 = c.context.waitForEvent("page", { timeout: T });
    await page.click('[aria-label="Account menu"]', { timeout: T });
    await page.locator('[role="menuitem"]:has-text("Switch account")').first().click({ timeout: T });
    await page.locator(`[data-testid="switch-account"] [role="menuitem"]:has-text("${C1}")`).first().click({ timeout: T });
    const asking = await opening3;
    const made = [];
    asking.on("console", (m) => m.text().startsWith("STATEMENT_MADE ") && made.push(m.text().slice(15)));
    await asking.waitForSelector("#view-ask:not([hidden])", { timeout: T });
    check(new URL(asking.url()).pathname === "/switch.html" && !new URL(asking.url()).searchParams.has("enter"), `(b) the window is at ${asking.url()}`);
    check((await sessionSub(c, wallet)) === C2, `(b) while the window asks, the wallet's session is ${await sessionSub(c, wallet)}`);
    await asking.waitForSelector("#ask-switch:not([disabled])", { timeout: 5000 });
    await asking.click("#ask-switch");
    const until = Date.now() + 60000;
    while (!asking.isClosed() && Date.now() < until) await page.waitForTimeout(100);
    check(asking.isClosed(), "(b) the window did not close");
    const shown = await pageNames(c, C1, "(b) after the switch");
    check((await page.evaluate(() => window.__stayed)) === mark, "(b) the wallet's page was loaded again");
    check((await sessionSub(c, wallet)) === C1, `(b) the wallet's session is ${await sessionSub(c, wallet)}`);
    check((await placedLast(c, WALLET)) === C1, `(b) placed last under the wallet's pages is ${await placedLast(c, WALLET)}`);
    check(made.length === 1 && made[0].startsWith("s1."), `(b) the vault's frame in the switching page made ${made.length} statement(s)`);
    check(statementsSeen(c).length === 0 && !c.visited.some((u) => u.includes("s1.")), "(b) a statement passed through an address");
    void shown;

    // (c) A switching page's window, opened by the wallet's page (which answers its hello), hands the
    // frames what the test gives it: the statement of (b) once more, and the same with a byte changed.
    const handOver = async (statement) => {
        // A request is pending: what is handed over is checked against it, and uses it up.
        const again = await makePending(page);
        check(again === "enter/begun" && (await pendingUnder(c, WALLET)), `(c) no request is pending under the wallet's pages (the vault's frame said ${again})`);
        const opening4 = c.context.waitForEvent("page", { timeout: T });
        await page.evaluate(
            ({ address, n }) => {
                const opened = window.open(`${address}&n=${n}&popup=1`, "_blank", "popup,width=480,height=640");
                window.addEventListener("message", (event) => {
                    if (event.source === opened && event.data?.type === "psibase/switch-hello") opened.postMessage({ type: "psibase/switch-opener", v: 1, n, request: null }, event.origin);
                });
            },
            { address: `${S}://supervisor.${root}/switch.html?${new URLSearchParams({ app: wallet, account: C2, path: "/" })}`, n: `${rand()}${rand()}` },
        );
        const sender = await opening4;
        await sender.waitForSelector("#view-ask:not([hidden])", { timeout: T });
        const answers = await sender.evaluate(
            ({ statement, app }) =>
                new Promise((resolve) => {
                    const heard = [];
                    window.addEventListener("message", (event) => {
                        if (event.data?.type === "psibase/entered-done") heard.push({ believed: event.data.believed, followed: event.data.followed });
                    });
                    let n = 0;
                    for (let i = 0; i < window.opener.frames.length; ++i) {
                        try {
                            if (window.opener.frames[i].location.origin !== location.origin) continue;
                        } catch {
                            continue;
                        }
                        window.opener.frames[i].postMessage({ type: "psibase/entered", v: 1, id: `again-${i}`, app, statement }, location.origin);
                        ++n;
                    }
                    setTimeout(() => resolve({ posted: n, heard }), 6000);
                }),
            { statement, app: wallet },
        );
        await sender.close();
        await page.bringToFront();
        return answers;
    };
    const replayed = await handOver(made[0] ?? "s1.AAAA");
    check(replayed.heard.length >= 1, `(c) no supervisor frame under the wallet's page answered the switching page's window (${JSON.stringify(replayed)})`);
    check(replayed.heard.every((h) => h.believed === false), `(c) the statement of the switch before, handed over again, was believed: ${JSON.stringify(replayed.heard)}`);
    check(!(await pendingUnder(c, WALLET)), "(c) the request a statement was checked against still stands: it is good once, believed or not");
    const changed = (made[0] ?? "s1.AAAAAAAA").replace(/.$/, (last) => (last === "A" ? "B" : "A"));
    const altered = await handOver(changed);
    check(altered.heard.length >= 1 && altered.heard.every((h) => h.believed === false), `(c) an altered statement was believed: ${JSON.stringify(altered.heard)}`);
    check((await placedLast(c, WALLET)) === C1 && (await sessionSub(c, wallet)) === C1, `(c) the wallet is now ${await sessionSub(c, wallet)}'s, and placed last is ${await placedLast(c, WALLET)}`);
    await stillAs(c, C1, C2, "after the statements handed over again");
    return `(a) ${noOutside ? "two senders, none taken (the window of another site NOT WALKED)" : "three senders, none taken"}; (b) switched to ${C1} in a window, the page never loaded again; (c) handed over again: ${JSON.stringify(replayed.heard)}, altered: ${JSON.stringify(altered.heard)}`;
});

await done(`accounts: ${A}, ${B}, ${C1}, ${C2}${noOutside ? `\nNOT WALKED: the message posted by a window of another site: ${noOutside}` : ""}`);
