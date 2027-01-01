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
// IN HOME (gofractally/psibase#2905): the two cases in which a transaction in the wallet finds no key that stands
// (the copy of the keys gone, the vault locked) are walked at the wallet's own address, and, as HOME'S OWN PAIR at
// the walk's end, with the wallet in Home, `home.<network>/@<wallet>/…`, where the vault's frame keeps its copy UNDER
// HOME'S PAGES. There the copy goes, and the vault is locked, WHILE HOME'S PAGE STANDS at the wallet: a load of
// Home's address in that state is put right by the dock itself, quietly (gofractally/psibase#3208), before anything
// is pressed. The Home suite's in-home.mjs is taken from Home ui e2e, or from the directory HOME_E2E names.
// THE DOCK'S ROUND WITH FRAMES APART (gofractally/psibase#3359): the round carries the request of the vault's frame
// under Home (`enter`), and the vault's own page gives the keys again WITH NO "Let home use <account>?" where its
// grant stands (the copy deleted under the standing page, the first time and again in the same tab), and ASKS where
// it does not: after the vault was locked by its holder (the pair's second case, and that case again with the person
// leaving the question and making the round by the note's press, the frame's notes made older than a minute); after
// the account's signing key was replaced on another device (two browsers, a passkey with a typed password: once for
// an account made in the browser whose key goes; and twice for an account that only LOGGED IN there, in the tab of
// the log-in and in a tab that never used the passkey. In all three THE QUESTION COMES FIRST. WHAT FOLLOWS THE
// PERSON'S YES IS THE VAULT'S TEN-MINUTE RULE: inside ten minutes of the passkey's last use on the way through the
// sign-in page in that tab the yes is enough, and otherwise the passkey is asked for, once, and the page then shows);
// and after a sign-out in Home's own menu, where the step holds that the person is left at a passkey question with
// nothing pushed, and says which road came. What is not reached by a person here is said at the walk's end as NOT
// REACHED, with the unit test that holds it (Supervisor ui src/sign-in/dock-round-note.test.ts). A `relogin=<name>`
// address typed by hand asks for nothing here either.
// A LOG-IN A PERSON PRESSED FOR, INTO AN APP THAT IS NOT THE DOCK (the walk's last step): the account's name typed on
// the sign-in page's first screen and "Log in" pressed, on the way into the wallet at its own address, in a browser
// new to the account, whose device has its passkey (the second browser of the first of those two rounds): the vault's
// own page SHOWS which app can now use which account, once, and asks nothing.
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
const { PROVIDER, S, SIGN_IN, T, accounts, app, browser, buttonSays, carryOn, check, done, equip, held, openOn, person, prompts, rand, readableName, root, scriptsAskedAgain, sessionSub, signOutEverywhere, snap, spelled, step, visible, wallet, welcome } = await import("./signin-lib.mjs");
// (An address as the walk keeps it, without the handle of what a passkey unlocked.)
const { noHandle } = await import("./signup-steps.mjs");

const SWITCH = "psibase-vault.test.partitioned";
const VAULT = `${S}://vault.${root}`;
const WALLET = `${S}://${wallet}.${root}`;
const HOME = `${S}://home.${root}`;
const APP = `${S}://${app}.${root}`;
const rootName = root.replace(/:\d+$/, "");
// THE ACCOUNTS: nine, each drawn of the readable kind (names.mjs), and the run says so. (The walk reads an account's
// name off pages and out of a statement's bytes, where it stands as it is spelled.)
const A = readableName("pa1");
const B = readableName("pb1");
const C1 = readableName("pc1");
const C2 = readableName("pd1");
const D = readableName("pe1");
const E = readableName("ph1");
const F = readableName("pi1");
const G = readableName("pj1");
const H = readableName("pk1");
accounts({ A, B, C1, C2, D, E, F, G, H });
// (After a sign-up, which ends in Home, an account's first entry into another app takes no passkey: the vault's own
// page hands its frame under the sign-in pages the account's signing key in the visit in which it gives Home's pages
// theirs, gofractally/psibase#3252. The three checks that were open for it are held as every other.)
const OPEN_CHECKS = {
    // OPEN (open-lines.mjs; gofractally/psibase#2905, which decides who leads the visitor there): a press in the wallet
    // that needs a key its pages do not hold, or one that no longer stands, leads nowhere; the person is told and left
    // on the page.
    "no-key-led-to-the-passkey-and-back": { issue: "2905", says: [/^pressed "Create token" with no key for \S+ under the wallet's pages: led nowhere, the page is still \/issuer$/] },
    "vault-locked-led-to-the-passkey-and-back": { issue: "2905", says: [/^pressed "Create token" with \S+'s vault locked: led nowhere, the page is still \/issuer$/] },
};
openOn(OPEN_CHECKS);
// (HELD, AND NO LONGER ON THAT LIST: a tab of Home at the wallet's place that learns of a sign-out made in another tab
// is taken to the sign-in page with nobody's press. It was open for gofractally/psibase#3407, which is mended: inside
// the dock the wallet's page for nobody asks the dock for the sign-in round. The first hold line of the step "AFTER A
// SIGN-OUT".)

// THE WRONG-EXPECTATION LINES (PLANTS=1), in the form of manage-keys.mjs beside this file, for the lines of the step
// "AFTER A SIGN-OUT", which are made by `hold`, and for the one line of each of the two steps "ITS KEY WENT" of the
// account that only logged in which holds what follows the person's yes (`hold`: each end of the ten-minute rule has
// the other end as its wrong expectation), and for the line of the step "AFTER A SIGN-OUT, WHAT A PASSKEY UNLOCKED
// BEFORE IT OPENS NOTHING" which holds how often the passkey was asked for: each is held as it is, and with PLANTS=1
// a wrong expectation is held too,
// in the same comparison at the same line, which must then turn red; the walk says so of each and goes on. Such a
// walk ends well only if every wrong expectation was reached and turned its line red (`wrongEnd`). WHAT THAT SHOWS,
// AND WHAT NOT: a line that held what is right is red for another expectation by construction, so the run shows
// which of these lines it REACHED and what was read at each. It does not show that a fault of the pages would be seen
// at them.
const PLANTS = process.env.PLANTS === "1";
/** Each wrong expectation that was held: its line, in words, and whether it turned red. */
const wrong = [];
const same = (found, expected) => JSON.stringify(found) === JSON.stringify(expected);
/** HELD: `found`, what was read, is what is `wanted`, or the step fails here, saying both. `fault`: the wrong expectation of this line. */
const hold = (what, found, wanted, fault) => {
    if (!same(found, wanted)) throw new Error(`${what}: found ${JSON.stringify(found)}, where ${JSON.stringify(wanted)} is held`);
    if (!PLANTS) return;
    const red = !same(found, fault);
    wrong.push({ what, red });
    console.log(`     WRONG EXPECTATION, ${what}: ${JSON.stringify(fault)} held in place of ${JSON.stringify(wanted)}: ${red ? "RED at this line, as it must be" : "NOT RED: THIS LINE HOLDS NOTHING"}`);
};
/** For the walk's end with PLANTS=1: every wrong expectation that was held, RED or NOT RED, and whether the run ends well for them (at least one was held, and each turned its line red). */
const wrongEnd = () => {
    if (!PLANTS) return { lines: "", well: true };
    const well = wrong.length > 0 && wrong.every((p) => p.red);
    return {
        lines: `\nTHE WRONG-EXPECTATION LINES (PLANTS=1): ${wrong.length} were held, each in place of what is right, at its own line:${wrong.map((p) => `\n   ${p.red ? "RED    " : "NOT RED"} ${p.what}`).join("")}\n${well ? "EVERY WRONG EXPECTATION TURNED ITS LINE RED." : "NOT EVERY WRONG EXPECTATION WAS REACHED AND RED: see above."}`,
        well,
    };
};

/**
 * A visitor whose browser keeps the vault's storage apart under each site. `hasPrf` false: the visitor's passkey gives
 * no secret, so it has a password, which is typed wherever the passkey is used (for the one account that is used in
 * two browsers: a passkey copied to another window gives no secret there either).
 */
const visitor = async (label, hasPrf = true) => {
    const p = await person(label, hasPrf);
    await p.context.addInitScript((key) => {
        if (location.hostname.startsWith("vault.")) localStorage.setItem(key, "1");
    }, SWITCH);
    p.requests = [];
    p.context.on("request", (r) => p.requests.push({ url: noHandle(r.url()), method: r.method(), body: r.postData() ?? "" }));
    /** What the vault's own page on the way into an app showed, each time it was reached. */
    p.grants = [];
    return p;
};

/**
 * WHERE IN THE TAB'S ROAD (`p.visited`) the vault's page on the way into an app stands that is up now: the place of
 * its last address there (and, were none noted yet, the place the next address takes).
 */
const grantVisit = (p) => {
    const at = p.visited.findLastIndex((u) => new URL(u).host === `vault.${root}` && new URL(u).pathname === "/grant.html");
    return at < 0 ? p.visited.length : at;
};
/**
 * Watches for the vault's page on the way into an app (`/grant.html`) and
 * does what a visitor would: where it asks, presses the control once it is
 * active (`approve`) or the way out; where it only shows, waits. What it
 * showed is noted in `p.grants`, with where in the tab's road that was
 * (`visit`: `grantVisit`, read as the screen is seen and before anything is
 * pressed). (`approve` null: it only looks, and presses nothing.)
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
                p.grants.push({ kind: "shown", title, visit: grantVisit(p) });
            } else if (/^Let .* use .*\?$/.test(title)) {
                // (Seen as it is first shown: the control is not active yet.)
                const early = await p.page.isDisabled("#act").catch(() => undefined);
                seen = key;
                // NOTED AS IT IS SEEN, before the control is waited for: what carries a sign-up on presses the control
                // of the vault's pages too (signup-steps.mjs `carryOn`) and may be the first to; the page asked all the same.
                const asked = { kind: "asked", title, lede: "", inactiveAtFirst: early, visit: grantVisit(p) };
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
/** Deletes what the vault's frame keeps under `origin`'s pages of one kind (the records whose id begins with `kind`). Returns how many there were. */
const dropUnder = (p, origin, kind) =>
    asVault(
        p,
        async ([name, kind]) => {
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
            const ids = (await run("readonly", (st) => st.getAllKeys())).map(String).filter((id) => id.startsWith(kind));
            for (const id of ids) await run("readwrite", (st) => st.delete(id));
            db.close();
            return ids.length;
        },
        [`psibase-vault@${origin}`, kind],
    );
/** Deletes the copies of grants kept under `origin`'s pages (as when the browser clears that storage). Returns how many there were. */
const dropGrantsUnder = (p, origin) => dropUnder(p, origin, "grant:");

// THE SIGN-IN PAGES' OWN COPY (gofractally/psibase#3252). The vault's frame under the sign-in pages signs an app's
// login with the account's signing key, which it keeps in its own place there. A sign-up's passkey is made on the
// vault's own page, so the vault's own page hands that frame the key: sealed for a request of the frame's, which the
// sign-in page carries to it in its address (`signer`), in the visit in which it gives an app's pages theirs. The
// sealed text comes back in the fragment of the sign-in page's address (`vk`), and its sealed one-time key waits with
// the node under a name of its own (`signer`).
const SIGN_IN_PAGES = `${S}://supervisor.${root}`;
/** The signing keys the vault's frame keeps under `origin`'s pages. */
const keysIn = (keeps, origin) => partitionOf(keeps, origin).filter((r) => r.id.startsWith("key:"));
/**
 * EVERYTHING the vault's frame keeps under the sign-in pages that is of an account's signing key: the keys, and THE
 * REQUEST IT KEEPS WAITING for one to be carried to it (Vault passkey/ops.ts `pk/key-begin`: its private half, the
 * account's name, the time). A round that hands the frame nothing leaves neither.
 */
const keyThingsUnderSignIn = (keeps) => partitionOf(keeps, SIGN_IN_PAGES).filter((r) => r.id.startsWith("key:") || r.id === "signer-key");
/** Deletes the signing keys kept under the sign-in pages (as when the browser clears that storage, or ends and drops what a framed page had stored). Returns how many there were. */
const dropKeysUnderSignIn = (p) => dropUnder(p, SIGN_IN_PAGES, "key:");
/** How long the sealed signing key of `name` is, as text: a version byte, a 12-byte nonce, the key with its chain, name, epoch and curve (71 bytes and the name), a 16-byte tag. Nothing more fits. */
const sealedKeyLength = (name) => Math.ceil(((100 + name.length) * 4) / 3);
/** The account's epoch in this browser, as the vault's host keeps it. */
const epochOf = async (p, name) => Number((await p.context.cookies(VAULT)).find((c) => c.name === `__Host-VE-${name}`)?.value);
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
/** Where the sign-in page keeps, for the tab, the handle of what a passkey last unlocked (Supervisor ui src/sign-in/passkey.ts `lastHandle`). */
const HANDLE_NOTE = "psibase.sign-in.last-handle.v1";
/**
 * THE TAB IS SENT ON TO `address` WITH THE TAB'S OWN HANDLE of what a passkey last unlocked in it, as the sign-in page
 * hands it to the vault's own page (Supervisor ui src/sign-in/main.ts `submitSession`: the `pk` mark of that page's
 * address). THE HANDLE NEVER LEAVES THE PAGE: the tab is brought to the sign-in page, whose own storage in this tab
 * keeps the note, and a script run IN THAT PAGE reads it and sends the tab on. The walk is told only whether there was
 * a handle (false: the tab keeps none, and it is sent nowhere), and what it records of the tab's addresses and of the
 * window's requests has a fixed word in the mark's place (signup-steps.mjs `noHandle`).
 */
const onWithTabsHandle = async (p, address) => {
    await p.page.goto(`${SIGN_IN}?${new URLSearchParams({ app: "home", path: "/" })}`);
    return p.page.evaluate(
        ([key, to]) => {
            let handle;
            try {
                handle = JSON.parse(window.sessionStorage.getItem(key) ?? "null")?.handle;
            } catch {
                // No note that can be read.
            }
            if (typeof handle !== "string") return false;
            // (Once this script has answered: the walk is not left asking a page that went.)
            setTimeout(() => window.location.assign(`${to}&pk=${encodeURIComponent(handle)}`), 0);
            return true;
        },
        [HANDLE_NOTE, address],
    );
};
/**
 * The vault's page on the way into `forApp`, opened by an address alone, with a request; and, where `signer` is
 * given, with a request for the sign-in pages' own copy too, as any page can write one into that address. Returns
 * what it showed and where it led: the sealed grant that came back (`sealed`), the sealed signing key that came back
 * (`carried`), and the reason where nothing did.
 * FOR `account`, WITH THE NUMBERS OF ITS KEYS (`owner`, `active`): account A with 0 and 0 where nothing is said.
 * `withTabsHandle`: the address carries the tab's own handle of what a passkey last unlocked too (`onWithTabsHandle`);
 * `handed` then says whether the tab kept one, and where it kept none the page was not opened and nothing else is
 * given.
 */
const openGrantPage = async (p, forApp, request, approve, signer, { account = A, owner = "0", active = "0", withTabsHandle = false } = {}) => {
    p.grants.length = 0;
    p.visited.length = 0;
    const stop = atGrantPage(p, approve);
    let handed;
    try {
        const back = `${SIGN_IN}?${new URLSearchParams({ step: "manage", app: forApp, path: "/" })}`;
        const address = `${VAULT}/grant.html?${new URLSearchParams({ account, app: forApp, enter: request, owner, active, return: back, ...(signer ? { signer } : {}) })}`;
        if (withTabsHandle) {
            handed = await onWithTabsHandle(p, address);
            if (!handed) return { handed, showed: [], sealed: null, carried: null, error: null };
            // (The tab stands at the sign-in page as it is sent on: the vault's page is waited for first.)
            await p.page.waitForURL((u) => u.host === `vault.${root}`, { timeout: T });
        } else await p.page.goto(address);
        await p.page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
        await p.page.waitForTimeout(300);
    } finally {
        stop();
    }
    const returned = p.visited.find((u) => new URL(u).host === `supervisor.${root}` && new URL(u).searchParams.get("vg") === "1") ?? "";
    const fragment = new URLSearchParams(new URL(returned || SIGN_IN).hash.slice(1));
    return { ...(withTabsHandle ? { handed } : {}), showed: p.grants.map((g) => g.kind), sealed: fragment.get("vg"), carried: fragment.get("vk"), error: new URL(returned || SIGN_IN).searchParams.get("vg_error") };
};
/** What `openGrantPage` gave, with a length in the place of each sealed text: for a line of the run. */
const inShort = (did) => JSON.stringify({ ...did, sealed: did.sealed?.length ?? null, carried: did.carried?.length ?? null });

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

// THE WALLET IN HOME (gofractally/psibase#2905). A person uses the wallet in Home, `home.<network>/@<wallet>/…`: the
// wallet's page is in Home's frame, the tab's own page is Home's, and what the vault's frame keeps there it keeps
// UNDER HOME'S PAGES. A transaction there that this device cannot sign (no copy of the keys under Home's pages, or
// the vault locked) is answered to the wallet's page as not sent, and THE DOCK LEADS THE PERSON (Home ui
// key-round.ts): the tab goes BY ITSELF, once for the account, to the network's sign-in page in the round that mends
// it, and comes back to Home's own address of the same place.
const { appIn } = await import(new URL("in-home.mjs", process.env.HOME_E2E ?? new URL("../../../Home/ui/e2e/", import.meta.url).href).href);
/** Home's own address of the wallet's "Issue" page: the place the tab is at, and is brought back to. */
const ISSUE_PLACE = `/@${wallet}/issuer`;
/** Whether the tab is on a page of Home (the node's own page on the way in to it, `/common/…`, is not one). */
const atHome = (tab) => {
    const at = new URL(tab.url());
    return at.host === `home.${root}` && !at.pathname.startsWith("/common/");
};
/**
 * THE WALLET'S "Issue" PAGE IN HOME, in `p`'s tab: Home's own address of it typed into the tab. Gives the wallet's
 * page (`page`: the tab, answering as the wallet's document while Home shows it, Home ui e2e in-home.mjs `asPage`)
 * and where it is (`inHome`).
 */
const toIssueInHome = async (p) => {
    const inHome = appIn(p.page, wallet, root);
    const page = inHome.asPage();
    await page.goto(`${HOME}${ISSUE_PLACE}`);
    await inHome.shown();
    const at = new URL(p.page.url());
    check(inHome.where() === "home" && `${at.pathname}${at.search}` === ISSUE_PLACE, `the wallet's "Issue" page is not in Home's frame at ${ISSUE_PLACE}: the tab is at ${at.href}`);
    await page.locator("#create-precision").waitFor({ timeout: T });
    return { page, inHome };
};
/**
 * HOME'S NOTE OVER THE APP IN FRONT, where one is up (Home ui main.ts: `#note`, on `#cover`): what it says and its
 * presses (their words, and what each does). Nothing where none is up.
 */
const homeNote = async (tab) => {
    if (!atHome(tab) || !(await visible(tab, "#note:not([hidden])"))) return undefined;
    return tab.evaluate(() => ({
        said: [...document.querySelectorAll("#note p")].map((p) => p.textContent.trim()).join(" "),
        presses: [...document.querySelectorAll("#note button")].map((b) => ({ says: b.textContent.trim(), does: b.dataset.do ?? "" })),
    }));
};
/**
 * THE ACCOUNTS HOME'S TAB KEEPS AS TAKEN TO THE PASSKEY BY ITSELF (Home ui key-round.ts `KEY_MARK`: a list in the
 * tab's own storage under Home's pages), as the walk names them. KEPT BY NETWORK (Home ui by-network.ts
 * `filedName`): under the list's name, `@`, and the chain's id in small letters, which the page asks of the node as
 * Home does.
 */
const keyMarks = async (tab) => {
    check(atHome(tab), `the tab is at ${tab.url()}: what it keeps under Home's pages cannot be read there`);
    const kept = await tab.evaluate(async () => window.sessionStorage.getItem(`psibase-home-key-round@${(await (await fetch("/common/chainid", { cache: "no-store" })).json()).toLowerCase()}`));
    const list = kept ? JSON.parse(kept) : [];
    check(Array.isArray(list), `Home's tab keeps ${kept} where its list of accounts is`);
    return list.map(spelled);
};
/**
 * THE FIRST ADDRESS OF THE SIGN-IN PAGE THE TAB CAME TO IN THIS STEP: what it asked (`asked`: as it is, a value longer
 * than a place's, the vault's request among them, by its length alone; `enter`: that request), and whether it is THE
 * DOCK'S OWN ROUND (`docks`; Home ui key-round.ts `roundAddress`): for Home, back to the place the tab was at, with
 * `refresh` and `asked`, AND SAYING ITS CAUSE (`why`: "no-key" or "locked"; gofractally/psibase#3359: the sign-in
 * page then needs no note of the supervisor's frame, nor its minute, to know what the round is for).
 */
const firstAsked = (p) => {
    const first = p.visited.map((u) => new URL(u)).find((u) => u.host === `supervisor.${root}` && u.pathname === "/sign-in.html");
    const asked = first ? Object.fromEntries([...first.searchParams].map(([k, v]) => [k, k === "enter" || v.length > 40 ? `(${v.length} characters)` : v])) : undefined;
    return {
        asked,
        enter: first?.searchParams.get("enter") ?? "",
        docks: !!asked && asked.app === "home" && asked.path === ISSUE_PLACE && asked.refresh === "1" && asked.asked === "1" && (asked.why === "no-key" || asked.why === "locked"),
    };
};
/**
 * WHAT COMES IN HOME, told as it is found, from `since` on (the press of "Create token" in the wallet in Home, or,
 * with `within`, a change made under the standing page before anything is pressed), `n` tokens being in the wallet's
 * list:
 *   - `taken`: THE TAB LEFT HOME BY ITSELF. What asks on the way is answered as a person does: the vault's page on
 *     the way into an app by `atGrantPage`, which the step has running; the vault's own "Back to …" after it was
 *     unlocked, and the sign-in page's "Back to …", by ONE press each here (`said`: what those two screens said).
 *     `back`: the tab is at Home's address of the wallet's "Issue" page again within 90 s; where it is not, `at`.
 *     `asked`: what the first address of the sign-in page asked, the vault's request (`enter`) by its length alone;
 *     `docks`: that address is the dock's own round (`firstAsked`).
 *   - `note`: Home's note came up over the wallet: its words and presses.
 *   - `sent`: a token more is in the wallet's list.
 *   - `nothing`: none of these in 20 s (`within`: in that many ms), and what the wallet's page says of a refusal.
 */
const whatComes = async (p, page, inHome, n, { since = Date.now(), within, left = false } = {}) => {
    const tab = p.page;
    const said = [];
    // (`left`: the tab was seen to leave Home before this was asked.)
    let away = left;
    const taken = async (back) => {
        if (back) await inHome.shown().catch(() => {});
        return {
            kind: "taken",
            back,
            said,
            ...firstAsked(p),
            way: route(p),
            ...(back ? {} : { at: tab.url().slice(0, 200), says: ((await tab.locator("body").innerText().catch(() => "")) ?? "").replace(/\s+/g, " ").slice(0, 260) }),
        };
    };
    for (;;) {
        const at = new URL(tab.url());
        if (atHome(tab)) {
            if (away && `${at.pathname}${at.search}` === ISSUE_PLACE) return taken(true);
            if (!away) {
                const note = await homeNote(tab);
                if (note) return { kind: "note", note };
                if ((await tokens(page).catch(() => [])).length > n) return { kind: "sent" };
                if (Date.now() - since > (within ?? 20000)) {
                    const refused = ((await page.locator('[data-testid="create-refused"]').first().innerText({ timeout: 500 }).catch(() => "")) ?? "").replace(/\s+/g, " ").trim();
                    return { kind: "nothing", says: refused ? `the wallet's page says "${refused.slice(0, 220)}"` : "the wallet's page says nothing of a refusal" };
                }
            }
        } else {
            away = true;
            if (at.host === `vault.${root}` && at.pathname === "/passkey.html") {
                const back = tab.locator(`button:has-text("Back to home.${rootName}")`).first();
                if (await back.isVisible().catch(() => false)) {
                    said.push(`the vault's page: "${((await tab.locator("main").innerText().catch(() => "")) ?? "").replace(/\s+/g, " ").trim().slice(0, 260)}"`);
                    await back.click({ timeout: 5000 }).catch(() => {});
                }
            } else if (at.host === `supervisor.${root}` && (await visible(tab, "#view-done:not([hidden]) #done-go:not([hidden])"))) {
                said.push(`the sign-in page: "${((await tab.locator("#done-detail").innerText().catch(() => "")) ?? "").trim()}" [${((await tab.locator("#done-go").innerText().catch(() => "")) ?? "").trim()}]`);
                await tab.click("#done-go", { timeout: 5000 }).catch(() => {});
            }
        }
        if (Date.now() - since > 90000) return taken(false);
        await tab.waitForTimeout(150);
    }
};
/** `whatComes`, in words. */
const comesSaid = (came) =>
    came.kind === "taken"
        ? `THE TAB WAS TAKEN BY ITSELF, ${came.docks ? "by the dock's own round" : "NOT by the dock's own round"} (the sign-in page was asked ${came.asked ? JSON.stringify(came.asked) : "nothing: the tab was never there"}), by way of ${came.way || "no address"}${came.said.length ? `; on the way: ${came.said.join("; ")}` : ""}; ${came.back ? `it is back at Home's ${ISSUE_PLACE}` : `90 s later it is NOT back: it is at ${came.at}: "${came.says}"`}`
        : came.kind === "note"
          ? `HOME'S NOTE IS OVER THE WALLET: "${came.note.said}" ${JSON.stringify(came.note.presses)}; the tab stayed`
          : came.kind === "sent"
            ? "IT WAS SENT: a token more is in the wallet's list; the tab stayed and no note came"
            : `NOTHING CAME: the tab stayed, no note, no token; ${came.says}`;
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
/**
 * AFTER "Create token" IN HOME WHERE THIS DEVICE CAN SIGN: the token is in the wallet's list within a minute, with
 * the tab in Home all along. It fails, saying which, where the tab leaves Home or Home's note comes up over the
 * wallet instead.
 */
const madeInHome = async (p, page, n, what) => {
    for (const end = Date.now() + 60000; ; ) {
        if (!atHome(p.page)) throw new Error(`${what}: the tab left Home for ${p.page.url().slice(0, 200)}`);
        const note = await homeNote(p.page);
        if (note) throw new Error(`${what}: Home's note is over the wallet: "${note.said}" ${JSON.stringify(note.presses)}`);
        if ((await tokens(page).catch(() => [])).length > n) return;
        if (Date.now() > end) throw new Error(`${what}: no token was created in 60 s; the tab is at ${p.page.url()}`);
        await p.page.waitForTimeout(200);
    }
};
/**
 * DONE AGAIN IN HOME: the token is created, the passkey is not asked for, the tab never leaves Home, and Home lets
 * its mark for `name` go: this device signed a transaction the person made, which is the one thing that does.
 */
const doneAgainInHome = async (p, page, name, n) => {
    await page.locator("#create-precision").waitFor({ timeout: T });
    check((await tokens(page)).length === n, "a token was created while this device could not sign");
    p.log.length = 0;
    p.visited.length = 0;
    await createToken(page);
    await madeInHome(p, page, n, `"Create token" pressed again in Home`);
    check(prompts(p).get === 0 && prompts(p).create === 0, `done again, the passkey: ${JSON.stringify(prompts(p))}`);
    check(p.visited.every((u) => new URL(u).host === `home.${root}`), `done again, the tab went by ${route(p)}`);
    // (Home hears that this device signed from the supervisor's frame, beside the wallet's own answer: read until
    // the mark is gone, 10 s at most.)
    let marks = await keyMarks(p.page);
    for (const end = Date.now() + 10000; marks.includes(name) && Date.now() < end; marks = await keyMarks(p.page)) await p.page.waitForTimeout(200);
    check(!marks.includes(name), `this device signed for ${name} and Home's tab still keeps ${JSON.stringify(marks)} as taken to the passkey`);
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
const pageOf = (u) => new URL(u).host.split(".")[0] + new URL(u).pathname;
/**
 * THE ROAD OF THIS STEP, VISIT BY VISIT (`p.visited`; a page come to twice in a row is said once), and at each visit of
 * the vault's page on the way into an app WHAT THAT PAGE DID THERE, as `atGrantPage` noted it: ASKED, SHOWED, or
 * neither.
 */
const roadSaid = (p) => {
    const visits = [];
    p.visited.forEach((u, i) => {
        const at = pageOf(u);
        const last = visits[visits.length - 1];
        if (last && last.at === at) last.to = i;
        else visits.push({ at, from: i, to: i });
    });
    return (
        visits
            .map((v) => {
                if (v.at !== "vault/grant.html") return v.at;
                const did = p.grants.filter((g) => g.visit >= v.from && g.visit <= v.to).map((g) => (g.kind === "asked" ? "ASKED" : "SHOWED"));
                return `${v.at} [${did.join(", ") || "neither asked nor showed"}]`;
            })
            .join(" > ") || "no address"
    );
};
/**
 * THE QUESTION CAME BEFORE THE PASSKEY: a visit of the vault's page on the way into an app at which that page ASKED
 * stands earlier in the tab's road than the first visit of the vault's passkey page (or no passkey page was come to at
 * all). False where the page asked only after the passkey page, and where it did not ask.
 */
const askedBeforePasskey = (p) => {
    const first = p.visited.findIndex((u) => pageOf(u) === "vault/passkey.html");
    return p.grants.some((g) => g.kind === "asked" && (first < 0 || g.visit < first));
};
/**
 * The account's signing key, sealed for the vault's frame under the sign-in pages, as it passed through addresses in
 * this step (`vk` in a fragment): each text, and EVERY page whose address had that text anywhere in it.
 */
const carriedSeen = (p) =>
    [...new Set(p.visited.map((u) => new URLSearchParams(new URL(u).hash.slice(1)).get("vk")).filter(Boolean))].map((text) => ({ text, at: [...new Set(p.visited.filter((u) => u.includes(text)).map(pageOf))] }));
/** The requests of this step that had `text` in their address (the fragment is in no request) or in what they sent. */
const requestsWith = (p, text) => p.requests.filter((r) => r.url.split("#")[0].includes(text) || r.body.includes(text));
/** What `p`'s browser left with the node under `slot` in this step: `times` times, each left and then taken before the next. Returns what was left. */
const leftAndTaken = (p, slot, times) => {
    const puts = transit(p, slot).filter((r) => r.method === "PUT");
    const takes = transit(p, `${slot}/take`).filter((r) => r.method === "POST");
    check(puts.length === times && takes.length === times, `${slot} was left ${puts.length} time(s) and taken ${takes.length}, not ${times} each`);
    const order = [...puts, ...takes].sort((x, y) => p.requests.indexOf(x) - p.requests.indexOf(y)).map((r) => r.method);
    check(order.join() === Array.from({ length: times }, () => "PUT,POST").join(), `${slot} was not left and then taken, each in turn: ${order}`);
    return puts.map((r) => r.body);
};
/** The requests of this step that opened the vault's own page with a request of the sign-in pages' frame in the address. */
const askedForKey = (p) => p.requests.filter((r) => new URL(r.url).host === `vault.${root}` && new URL(r.url).pathname === "/grant.html" && new URL(r.url).searchParams.has("signer"));
// WHEN AN APP'S LOGIN IS MADE, as the node sees it. The plugins under the sign-in pages sign a login with the
// account's key and have the node exchange it for a session (`POST /login`), unless they still hold a session they
// made for that app before; either way they then give the session to the app's host
// (`POST <app>/common/set-host-cookie`), and take it back by the same address.
/** The logins signed with an account's key that the node was asked to exchange in this step: where each stands among the step's requests. */
const loginsSigned = (p) => p.requests.flatMap((r, i) => (r.method === "POST" && new URL(r.url).pathname === "/login" ? [i] : []));
/** The times `host` was given a session by the sign-in pages in this step, or had one taken back: where each stands among the step's requests. */
const sessionsSet = (p, host) => p.requests.flatMap((r, i) => (r.method === "POST" && r.url === `${S}://${host}.${root}/common/set-host-cookie` ? [i] : []));
/**
 * THE LOGINS SIGNED ON THE WAY INTO `host` IN THIS STEP (`loginsSigned`): those the node was asked to exchange BEFORE
 * the sign-in page posted a session to the app's entering page (`before`; all of the step's where it posted none). An
 * app's own pages may have more signed once they are loaded: those are not the round's, and are counted apart
 * (`after`).
 */
const loginsOnTheWay = (p, host) => {
    const at = p.requests.findIndex((r) => r.method === "POST" && r.url.split("#")[0] === `${S}://${host}.${root}/common/enter`);
    const signed = loginsSigned(p);
    const before = signed.filter((i) => at < 0 || i < at).length;
    return { before, after: signed.length - before };
};
/** Where among this step's requests the visitor came back from the vault's own page (the sign-in page, marked so in its address); -1: they did not. */
const cameBackAt = (p) => p.requests.findIndex((r) => r.method === "GET" && new URL(r.url).host === `supervisor.${root}` && new URL(r.url).pathname === "/sign-in.html" && new URL(r.url).searchParams.get("vg") === "1");
/** What is said of a round that was still going from page to page when the wait for it ended. */
const STILL_GOING = "no page: it was still going round";
/** Where a round comes to rest: on the sign-in page's accounts ("the accounts"), or in the app `host` (its name). */
const cameToRest = async (page, host, ms = 60000) => {
    const inApp = async () => {
        const at = new URL(page.url());
        return at.host === `${host}.${root}` && !at.pathname.startsWith("/common/enter") && (await page.locator('script[src="/common/enter.js"]').count()) === 0;
    };
    for (const end = Date.now() + ms; ; ) {
        try {
            if (new URL(page.url()).host === `supervisor.${root}` && (await page.locator("#view-account:not([hidden]) #acct-list button").count()) > 0) return "the accounts";
            if (await inApp()) {
                await page.waitForTimeout(400);
                if (await inApp()) return host;
            }
        } catch {
            // Between pages.
        }
        if (Date.now() > end) throw new Error(`the round did not come to rest; at ${page.url().slice(0, 120)}`);
        await page.waitForTimeout(150);
    }
};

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

/** The keys `rows` name, for a line of the run: the head of each key's public name, its epoch and its account. */
const named = (rows) => rows.map((r) => `${r.id.slice(0, 14)}… (epoch ${r.epoch}, ${r.account})`).join(", ") || "nothing";
/** What kinds of record `rows` are, for a line of the run: the head of each record's name. */
const kinds = (rows) => rows.map((r) => r.id.slice(0, 14)).join(", ") || "nothing";
/** The signing keys of `account` that the vault's origin keeps, in every place of its: under each site's pages and (`own`) in the place of its own pages. Each with its place. */
const keysOf = (keeps, account, { own = true } = {}) =>
    Object.entries(keeps)
        .filter(([place]) => place.startsWith("psibase-vault@") || (own && place === "psibase-vault"))
        .flatMap(([place, rows]) => rows.filter((r) => r.id.startsWith("key:") && r.account === account).map((r) => `${r.id.slice(0, 14)}… (epoch ${r.epoch}) in ${place}`));
/** The sealed one-time keys left with the node in this step, for an app's pages (`key`) and for the sign-in pages' frame (`signer`): which, each time. */
const leftSealed = (p) => ["signer", "key"].flatMap((slot) => transit(p, slot).filter((r) => r.method === "PUT").map(() => slot));
/**
 * A round nobody pressed for, into `host`: the sign-in page's address as an app's own page writes it by itself
 * (common-lib account.ts `quietPage`). Returns where the visitor came to rest. (Some seconds pass first: a visitor
 * who is back on the sign-in page within eight seconds of being sent into an app is taken to have been sent back by
 * the app, which this is not.)
 */
const quietRound = async (p, host) => {
    await p.page.waitForTimeout(8500);
    await p.page.goto(`${SIGN_IN}?${new URLSearchParams({ app: host, path: "/", quiet: "1" })}`);
    return cameToRest(p.page, host);
};

// A SIGN-OUT THAT LANDS WHILE THE VAULT'S OWN PAGE SHOWS ITS QUESTION. That page looks at the key it keeps for the
// account as it starts, and then waits on a person for as long as they let it. "Sign out", pressed in another tab
// meanwhile, reaches the vault's own place as the account's raised epoch and as nothing else: the key is still there.
// So the page looks again once it is answered (Vault enter/page.ts `stillStands`), and what makes a grant reads the
// key out only while it stands (keystore.ts `signingKeyForGrant`).
/** Whether the passkeys of the visitor's device answer by themselves when one is asked for (as in every other step), or WAIT TO BE TOUCHED: a passkey that is asked for is then seen being asked for, and nothing follows from it. */
const passkeysAnswer = (p, on) => p.cdp.send("WebAuthn.setAutomaticPresenceSimulation", { authenticatorId: p.authenticatorId, enabled: on });
/** "Sign out", pressed on the sign-in page in a second tab, as a person does it while the first tab shows something else. */
const signOutInSecondTab = async (p) => {
    const tab = await p.context.newPage();
    try {
        await tab.goto(`${SIGN_IN}?step=manage&app=${app}&path=/`);
        await tab.waitForSelector("#btn-forget:not([hidden])", { timeout: T });
        await tab.click("#btn-forget");
        await welcome(tab);
    } finally {
        await tab.close();
    }
};
/** Waits until the vault's own page on the way into an app shows a question in the visitor's tab, with its control active. What it asks. */
const questionShown = async (p) => {
    await p.page.waitForURL((u) => u.host === `vault.${root}` && u.pathname === "/grant.html", { timeout: T });
    await p.page.waitForSelector("#act:not([hidden]):not([disabled])", { timeout: T });
    return ((await p.page.textContent("#title")) ?? "").trim();
};
const AT_THE_PASSKEY = "the account's passkey is asked for";
const BACK_WITHOUT = "the visitor is back at the sign-in page, and no passkey was asked for";
/** After the question was answered yes: waits until the passkey is asked for (it waits to be touched: `passkeysAnswer`), or the visitor is back from the vault's page without that. Which. */
const afterTheYes = async (p) => {
    for (const end = Date.now() + T; ; ) {
        if (prompts(p).get > 0) return AT_THE_PASSKEY;
        if (cameBackAt(p) >= 0) return BACK_WITHOUT;
        if (Date.now() > end) throw new Error(`after the yes neither the passkey was asked for nor was the visitor back; at ${p.page.url().split(/[?#]/)[0]}`);
        await p.page.waitForTimeout(100);
    }
};
/** What the vault keeps and what passed, for a line of the run: nothing of it is a sealed text or a key. */
const handedOver = (p, keeps, account, host) =>
    `sealed texts in addresses: ${sealedSeen(p).length} for an app's pages, ${carriedSeen(p).length} for the sign-in pages; left with the node: ${leftSealed(p).join(", ") || "nothing"}; under ${host}'s pages: ${grantsIn(keeps, `${S}://${host}.${root}`).length} grant(s); under the sign-in pages: ${kinds(keyThingsUnderSignIn(keeps))}; the vault keeps of ${account}: ${keysOf(keeps, account).join("; ") || "no key"}`;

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
    a.carriedAtFirst = carriedSeen(a);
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
    // (The account's first epoch, as the vault's host keeps it: begun where the account had none, which leaves an
    // even number, and nothing raised it since.)
    const firstEpoch = await epochOf(a, A);
    for (const [origin, name] of [[HOME, "home"], [WALLET, wallet]]) {
        const placed = grantsIn(keeps, origin);
        check(placed.length === 1 && placed[0].app === name && placed[0].epoch === firstEpoch && firstEpoch % 2 === 0, `under ${name}'s pages: ${JSON.stringify(partitionOf(keeps, origin))} (the epoch is ${firstEpoch})`);
        // The partition holds a grant and nothing of the vault's own: no vault, no key of the key store, no mark.
        check(!partitionOf(keeps, origin).some((r) => r.id.startsWith("key:") || r.id.endsWith(`:${A}`) && !r.id.startsWith("grant:") || r.id === "own-page" || r.id === "enter-key"), `under ${name}'s pages: ${JSON.stringify(partitionOf(keeps, origin))}`);
    }
    // UNDER THE SIGN-IN PAGES the vault's frame keeps the account's signing key, the one the vault's own pages keep,
    // with its epoch: that is what signed the wallet's login with no passkey. And nothing else of the vault's: no
    // vault, no mark, no grant, and no request left waiting.
    const under = partitionOf(keeps, SIGN_IN_PAGES);
    check(under.length === 1 && under[0].id.startsWith("key:") && own.includes(under[0].id) && under[0].account === A && under[0].epoch === firstEpoch && firstEpoch % 2 === 0, `under the sign-in pages: ${JSON.stringify(under)} (the epoch is ${firstEpoch})`);
    return `by way of ${route(a)}`;
});

await step(a, "WHAT THE NODE WAS SENT on that way: for each of the two apps the sealed one-time key of its pages' keys, left once and taken once by the frame; the sealed keys themselves went in an address's fragment and in no request; the sign-up's two sign-ins, each left once and taken once; and the account's signing key for the vault's frame under the sign-in pages: sealed, once, in the fragment of the sign-in page's address and of no other, in no request, with its sealed one-time key left once and taken once under a name of its own", async () => {
    // (The keys for an app's pages come from the vault's own page sealed, in the fragment of the sign-in page's
    // address, and their one-time key, sealed too, is left with the node for the frame: gofractally/psibase#2380.)
    const sealed = a.sealedAtFirst;
    check(sealed.length === 2 && sealed.every((s) => /^[A-Za-z0-9_-]{200,}$/.test(s)), `sealed keys seen in addresses: ${sealed.map((s) => s.length)}`);
    const carrying = sealed.flatMap((s) => requestsWith(a, s));
    check(carrying.length === 0, `the sealed keys were in a request: ${carrying.map((r) => r.method + " " + r.url.slice(0, 80))}`);
    // HPKE: 65 bytes of the sender's point, the 32-byte key, a 16-byte tag: 113 bytes, 151 characters.
    const keys = leftAndTaken(a, "key", 2);
    check(keys.every((k) => /^[A-Za-z0-9_-]{151}$/.test(k)), `the sealed one-time keys are ${keys.map((k) => k.length)} characters`);
    // The account's sign-in to Home, where the sign-up ends, and its sign-in to the supervisor itself: each left once and taken once, each named for its own.
    const signIns = [leftAndTaken(a, "login/home", 1)[0], leftAndTaken(a, "login/supervisor", 1)[0]];
    check(signIns.every((s) => s.startsWith(`${A}.`)), "a sign-in was left under another name than the account's");
    // THE SIGN-IN PAGES' OWN COPY (gofractally/psibase#3252). It came back from the vault's own page ONCE, on the pass
    // for Home's keys (on the pass for the wallet's the frame kept the key and asked for none), and it is the size of
    // one sealed key. It was in the fragment of the sign-in page's address AND OF NO OTHER PAGE'S, and in no request.
    const carried = a.carriedAtFirst;
    check(
        carried.length === 1 && /^[A-Za-z0-9_-]+$/.test(carried[0].text) && carried[0].text.length === sealedKeyLength(A) && carried[0].at.join() === "supervisor/sign-in.html",
        `the sealed signing key seen in addresses: ${JSON.stringify(carried.map((c) => ({ characters: c.text.length, at: c.at })))}; one of ${sealedKeyLength(A)} characters at supervisor/sign-in.html was expected`,
    );
    const forwarding = requestsWith(a, carried[0].text);
    check(forwarding.length === 0, `the sealed signing key was in a request: ${forwarding.map((r) => r.method + " " + r.url.slice(0, 80))}`);
    // Its sealed one-time key waited with the node under a name of its own, was left once and taken once.
    const signerKeys = leftAndTaken(a, "signer", 1);
    check(signerKeys.every((k) => /^[A-Za-z0-9_-]{151}$/.test(k)), `the sealed one-time key of the signing key is ${signerKeys.map((k) => k.length)} characters`);
    // And the request it was sealed for (the public half the frame under the sign-in pages made) went to the vault's own page, in its address, and nowhere else.
    const withSigner = a.requests.filter((r) => /[?&]signer=/.test(r.url)).map((r) => pageOf(r.url));
    check(withSigner.length >= 1 && withSigner.every((w) => w === "vault/grant.html"), `the sign-in frame's request was sent to ${[...new Set(withSigner)].join(", ") || "nobody"}`);
    // The sign-up service was told the ticket, the name and two public keys, and nothing of the rest.
    const told = a.requests.filter((r) => new URL(r.url).host === `x-signup.${root}` && r.method === "POST");
    check(told.every((r) => ![...sealed, ...keys, carried[0].text, ...signerKeys].some((s) => r.body.includes(s))), "the sign-up service was sent what was sealed for an app's pages or for the sign-in pages");
    // The frame's request (its public half) went to the sign-in page and the vault's own pages in addresses, and nowhere else.
    const withRequest = a.requests.filter((r) => /[?&]enter=/.test(r.url)).map((r) => new URL(r.url).host.split(".")[0] + new URL(r.url).pathname);
    check(withRequest.every((w) => w === "supervisor/sign-in.html" || w === "vault/passkey.html" || w === "vault/grant.html"), `the request was sent to ${[...new Set(withRequest)]}`);
    return `sealed keys of ${sealed.map((s) => s.length).join(" and ")} characters, in no request; their sealed one-time keys of 151, each left once and taken once; two sign-ins, each once; the signing key for the sign-in pages' frame: sealed, ${carried[0].text.length} characters, at ${carried[0].at.join()} alone and in no request, its one-time key left once and taken once`;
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

await step(a, `A ROUND NOBODY PRESSED FOR, WITH NOTHING LEFT UNDER THE PAGES (what the vault's frames kept under ${app}'s pages and under the sign-in pages is deleted, as when the browser ends and drops what framed pages had stored; ${app}'s session stays, and the sign-in pages still hold the one they made for it): the sign-in page has no key to sign a login with and signs none, it goes on with the session it holds; the vault's own page, whose own records say ${app} was given this account's keys, asks nothing and gives ${app}'s pages theirs again, and with them the sign-in pages' frame its signing key again, sealed, in the fragment of the sign-in page's address and in no request; no passkey`, async () => {
    check((await dropGrantsUnder(a, APP)) === 1, "no copy was under the app's pages to begin with");
    check((await dropKeysUnderSignIn(a)) === 1, "no key was under the sign-in pages to begin with");
    a.grants.length = 0;
    a.requests.length = 0;
    a.visited.length = 0;
    a.log.length = 0;
    const stop = atGrantPage(a, null);
    let rest;
    try {
        rest = await quietRound(a, app);
        await a.page.waitForTimeout(500);
    } finally {
        stop();
    }
    check(rest === app && (await sessionSub(a, app)) === A, `the round came to rest at ${rest}; ${app}'s session is ${await sessionSub(a, app)}`);
    check(a.grants.length === 0, `the vault's page: ${JSON.stringify(a.grants.map((g) => g.kind))}`);
    const asked = askedForKey(a);
    check(asked.length === 1 && new URL(asked[0].url).searchParams.get("quiet") === "1", `the vault's own page was opened with the sign-in frame's request ${asked.length} time(s)`);
    const keeps = await vaultKeeps(a);
    const under = keysIn(keeps, SIGN_IN_PAGES);
    check(under.length === 1 && under[0].account === A && under[0].epoch === (await epochOf(a, A)), `under the sign-in pages: ${named(under)}`);
    check(grantsIn(keeps, APP).length === 1, `under the app's pages: ${JSON.stringify(grantsIn(keeps, APP))}`);
    const carried = carriedSeen(a);
    check(
        carried.length === 1 && carried[0].text.length === sealedKeyLength(A) && carried[0].at.join() === "supervisor/sign-in.html",
        `the sealed signing key seen in addresses: ${JSON.stringify(carried.map((c) => ({ characters: c.text.length, at: c.at })))}; one of ${sealedKeyLength(A)} characters at supervisor/sign-in.html was expected`,
    );
    check(requestsWith(a, carried[0].text).length === 0, "the sealed signing key was in a request");
    leftAndTaken(a, "signer", 1);
    check(prompts(a).get === 0 && prompts(a).create === 0, `the passkey: ${JSON.stringify(prompts(a))}`);
    // (Nothing was signed before the key was there again.)
    check(loginsSigned(a).every((i) => i > cameBackAt(a)), `a login was signed before the visitor was back from the vault's page: at ${loginsSigned(a).join(", ")}, back at ${cameBackAt(a)}`);
    return `by way of ${route(a)}; asked nothing; the keys under ${app}'s pages and the signing key under the sign-in pages are there again`;
});

await step(a, `THE SAME ROUND WHERE THE VAULT'S OWN PAGE WOULD HAVE TO ASK (the sign-in page's note for that visit does not reach it: its mark is taken out of the address on the way): nobody pressed, so the page asks nothing and gives nothing. Nothing is sealed, for ${app}'s pages or for the sign-in pages; nothing is left with the node for either; the place under the sign-in pages stays empty; ${app}'s session is what it was; no passkey`, async () => {
    check((await dropGrantsUnder(a, APP)) === 1, "no copy was under the app's pages to begin with");
    check((await dropKeysUnderSignIn(a)) === 1, "no key was under the sign-in pages to begin with");
    let unmarked = 0;
    const marked = (url) => url.host === `vault.${root}` && url.pathname === "/grant.html" && url.searchParams.has("en");
    await a.context.route(marked, (r) => {
        const url = new URL(r.request().url());
        url.searchParams.delete("en");
        ++unmarked;
        return r.fulfill({ status: 302, headers: { location: url.href } });
    });
    a.grants.length = 0;
    a.requests.length = 0;
    a.visited.length = 0;
    a.log.length = 0;
    let rest;
    let keeps;
    try {
        // (A round that does not come to rest is said below, after what it left is read.)
        rest = await quietRound(a, app).catch(() => STILL_GOING);
        // (The app's own page may make such a round by itself once it finds no key under it: that one is this step's too.)
        await a.page.waitForTimeout(3000);
        keeps = await vaultKeeps(a);
    } finally {
        await a.context.unroute(marked);
    }
    // WHAT IS LEFT, first: no key under the sign-in pages, nothing under the app's pages.
    check(keyThingsUnderSignIn(keeps).length === 0, `after a round nobody pressed for, which would have had to ask, under the sign-in pages: ${kinds(keyThingsUnderSignIn(keeps))}`);
    check(grantsIn(keeps, APP).length === 0, `after a round nobody pressed for, which would have had to ask, under the app's pages: ${JSON.stringify(grantsIn(keeps, APP))}`);
    // The round did reach the vault's own page with the frame's request (there was something to seal for), and came back saying why it gave nothing.
    const asked = askedForKey(a);
    check(unmarked >= 1 && asked.length >= 1 && asked.every((r) => new URL(r.url).searchParams.get("quiet") === "1"), `the vault's own page was opened with the sign-in frame's request ${asked.length} time(s); the mark was taken out ${unmarked} time(s)`);
    const back = a.visited.filter((u) => new URL(u).host === `supervisor.${root}` && new URL(u).searchParams.get("vg") === "1").map((u) => new URL(u).searchParams.get("vg_error"));
    check(back.length >= 1 && back.every((why) => why === "quiet"), `the vault's own page sent the visitor back with: ${back.join(", ") || "nothing"}`);
    check(carriedSeen(a).length === 0 && sealedSeen(a).length === 0, `a sealed text came back in an address: ${carriedSeen(a).length} for the sign-in pages, ${sealedSeen(a).length} for the app's pages`);
    check(leftSealed(a).length === 0, `a sealed one-time key was left with the node: ${leftSealed(a)}`);
    check(rest === app && (await sessionSub(a, app)) === A, `the round came to rest at ${rest}; ${app}'s session is ${await sessionSub(a, app)}`);
    check(prompts(a).get === 0 && prompts(a).create === 0, `the passkey: ${JSON.stringify(prompts(a))}`);
    return `by way of ${route(a)}; nothing sealed, nothing left with the node, nothing kept`;
});

/**
 * The visitor opens the app, the vault's own page asks, and the visitor says "Not now". Returns where the round came
 * to rest, after the checks of what such a round leaves, which are the same whatever the sign-in page did on the way
 * out: no key under the sign-in pages and no request waiting there for one, nothing under the app's pages, nothing sealed in any address, nothing left
 * with the node, nobody signed in to the app, the accounts shown, and no passkey.
 */
const openedAndDeclined = async (p, page) => {
    const before = await vaultKeeps(p);
    check(keysIn(before, SIGN_IN_PAGES).length === 0 && grantsIn(before, APP).length === 0, `to begin with, under the sign-in pages: ${named(keysIn(before, SIGN_IN_PAGES))}; under the app's pages: ${JSON.stringify(grantsIn(before, APP))}`);
    p.grants.length = 0;
    p.requests.length = 0;
    p.visited.length = 0;
    p.log.length = 0;
    const stop = atGrantPage(p, false);
    let rest;
    try {
        await page.goto(`${APP}/`);
        // (A round that does not come to rest is said below, after what it left is read.)
        rest = await cameToRest(page, app).catch(() => STILL_GOING);
        await page.waitForTimeout(500);
    } finally {
        stop();
    }
    // WHAT IS LEFT, first: no key under the sign-in pages, and nobody signed in to the app.
    const keeps = await vaultKeeps(p);
    check(keyThingsUnderSignIn(keeps).length === 0, `after "Not now", under the sign-in pages: ${kinds(keyThingsUnderSignIn(keeps))}`);
    check(!(await sessionSub(p, app)), `after "Not now" ${app}'s session is ${await sessionSub(p, app)}`);
    check(grantsIn(keeps, APP).length === 0, `after "Not now", under the app's pages: ${JSON.stringify(grantsIn(keeps, APP))}`);
    check(rest === "the accounts", `after "Not now" the visitor is at ${rest}`);
    // The vault's own page asked, once, with the frame's request in its address: there was something to seal for.
    check(p.grants.length === 1 && p.grants[0].kind === "asked", `the vault's page: ${JSON.stringify(p.grants.map((g) => g.kind))}`);
    check(askedForKey(p).length === 1, `the vault's own page was opened with the sign-in frame's request ${askedForKey(p).length} time(s)`);
    check(carriedSeen(p).length === 0 && sealedSeen(p).length === 0, `after "Not now" a sealed text came back in an address: ${carriedSeen(p).length} for the sign-in pages, ${sealedSeen(p).length} for the app's pages`);
    check(leftSealed(p).length === 0, `after "Not now" a sealed one-time key was left with the node: ${leftSealed(p)}`);
    check(prompts(p).get === 0 && prompts(p).create === 0, `the passkey: ${JSON.stringify(prompts(p))}`);
    return `by way of ${route(p)}; asked "${p.grants[0].title}"; nothing sealed, nothing left with the node, nothing kept, nobody signed in`;
};

await step(a, `NO KEY UNDER THE SIGN-IN PAGES, AND "Not now" (${app}'s own session is gone, as when it ran out; the sign-in pages still hold the one they made for it; the visitor opens ${app}): the sign-in page goes on as the account it remembers. It has no key to sign a login with and signs none: it gives ${app} the session it holds, and the frame's request goes with the visitor; the vault's own page asks, since nobody pressed. The visitor says "Not now": the session is taken back; nothing is sealed, for ${app}'s pages or for the sign-in pages; nothing is left with the node; the place under the sign-in pages stays empty; nobody is signed in to ${app}; and the accounts are shown`, async (page) => {
    await sessionGone(a, app);
    const how = await openedAndDeclined(a, page);
    const back = cameBackAt(a);
    const set = sessionsSet(a, app);
    check(loginsSigned(a).length === 0, `a login was signed with no key under the sign-in pages: ${loginsSigned(a).length}`);
    check(set.some((i) => i < back) && set.some((i) => i > back), `${app}'s host was given a session, or had one taken back, at ${set.join(", ") || "no time"}; the visitor was back from the vault's page at ${back}`);
    return `${how}; ${app}'s host was given the session held before the vault's page and had it taken back after`;
});

await step(a, `THE LOGIN IS OWED, AND "Not now" (the sign-in pages hold no session for ${app} any more, and no key to sign a login with; the visitor opens ${app} again): the sign-in page goes on as the account it remembers and asks for no passkey. It signs no login and gives ${app}'s host no session; the frame's request goes with the visitor, and the vault's own page asks. The visitor says "Not now": no login was signed and no session given at any time in the round; nothing is sealed; nothing is left with the node; the place under the sign-in pages stays empty; nobody is signed in to ${app}; and the accounts are shown`, async (page) => {
    const how = await openedAndDeclined(a, page);
    check(loginsSigned(a).length === 0, `a login was signed in a round the visitor said "Not now" in: ${loginsSigned(a).length}`);
    check(sessionsSet(a, app).length === 0, `${app}'s host was given a session, or had one taken back, ${sessionsSet(a, app).length} time(s) in a round whose login was owed`);
    return `${how}; no login signed, no session given`;
});

await step(a, "THE NOTE'S RULES, with the vault's page opened by an address alone (and, as any page can write one, with a request for the sign-in pages' own copy in that address): no note, a note for another app, for another account, an old one: it asks each time, and a visitor who says no is given nothing; nothing is sealed for the sign-in pages either, and nothing left with the node", async () => {
    const said = [];
    a.requests.length = 0;
    for (const [what, note] of [
        ["no note", undefined],
        ["another app's", { app, account: A }],
        ["another account's", { app: wallet, account: "somebody" }],
        ["one made 121 seconds ago", { app: wallet, account: A, at: Date.now() - 121_000 }],
    ]) {
        if (note) check((await leaveChosen(a, note)) === 204, `the note (${what}) was not kept`);
        const { request } = await forgedRequest();
        const did = await openGrantPage(a, wallet, request, false, (await forgedRequest()).request);
        check(did.showed.join() === "asked", `${what}: the vault's page ${did.showed.join() || "showed nothing"}`);
        check(did.sealed === null && did.carried === null && did.error === "declined", `${what}: it returned ${inShort(did)}`);
        said.push(what);
    }
    check(leftSealed(a).length === 0, `a visitor who said no each time, and a sealed one-time key was left with the node: ${leftSealed(a)}`);
    return said.join("; ");
});

let forged;
await step(a, "THE NOTE, USED ONCE: with a note for this app and this account the page shows and goes on; opened again at once, it asks", async () => {
    forged = await forgedRequest();
    // (And a request for the sign-in pages' own copy, of this script's making too: the next step is about what its maker gets.)
    forged.signer = await forgedRequest();
    check((await leaveChosen(a, { app: wallet, account: A })) === 204, "the note was not kept");
    a.requests.length = 0;
    const first = await openGrantPage(a, wallet, forged.request, false, forged.signer.request);
    check(first.showed.join() === "shown" && first.sealed && !first.error, `with the note: ${inShort(first)}`);
    forged.sealed = first.sealed;
    forged.carried = first.carried;
    const second = await openGrantPage(a, wallet, (await forgedRequest()).request, false, (await forgedRequest()).request);
    check(second.showed.join() === "asked" && second.carried === null && second.error === "declined", `opened again: ${inShort(second)}`);
    // (Left with the node in the two visits: the first's two sealed one-time keys, and nothing by the second.)
    check(leftSealed(a).sort().join() === "key,signer", `sealed one-time keys left with the node in the two visits: ${leftSealed(a)}`);
    return `shown, then asked`;
});

await step(a, "A FORGED REQUEST (a public half made by a page's own script), for an app's pages and for the sign-in pages' own copy: for each its maker gets a sealed text back and cannot open it: the sealed one-time key is not a page's to take, and no more than the sealed text comes back in the address; the vault's frame under the sign-in pages, which asked for nothing, keeps nothing of it", async (page) => {
    // The forger holds the private half and the sealed text, of each. What it lacks is the sealed one-time key.
    await page.goto(`${WALLET}/`);
    const tried = await page.evaluate(async (vault) => {
        const out = { cookies: document.cookie };
        for (const [slot, how] of [["key/take", "POST"], ["key", "PUT"], ["signer/take", "POST"], ["signer", "PUT"]]) {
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
    check(["key/take", "key", "signer/take", "signer"].every((slot) => /^refused|^403|^404/.test(tried[slot])), `an app's page asked the vault's host: ${JSON.stringify(tried)}`);
    // And each is still there for the vault's own code afterwards: the app's attempt took nothing.
    const still = await asVault(a, async () => [(await fetch("/common/transit/key/take", { method: "POST" })).status, (await fetch("/common/transit/signer/take", { method: "POST" })).status]);
    check(still.join() === "200,200", `after the app's attempt the vault's own takes answered ${still} (an app's pages' one-time key, the sign-in pages')`);
    check(forged.sealed.length >= 200, "no sealed grant was returned to open");
    // THE SIGN-IN PAGES' OWN COPY, sealed for the forged request: what came back in the address is the sealed key
    // and nothing with it (its length is that of one sealed key: the one-time key did not travel with it).
    check(
        typeof forged.carried === "string" && /^[A-Za-z0-9_-]+$/.test(forged.carried) && forged.carried.length === sealedKeyLength(A),
        `for the forged request of the sign-in pages' copy, ${typeof forged.carried === "string" ? `${forged.carried.length} characters${/^[A-Za-z0-9_-]+$/.test(forged.carried) ? "" : " in more than one part"}` : "nothing"} came back in the address; the sealed key alone is ${sealedKeyLength(A)}`,
    );
    // And the vault's frame under the sign-in pages, which had asked for nothing, keeps nothing of it.
    const under = keysIn(await vaultKeeps(a), SIGN_IN_PAGES);
    check(under.length === 0, `under the sign-in pages after the forged round: ${named(under)}`);
    return `an app's page: take ${tried["key/take"]}, and ${tried["signer/take"]} for the sign-in pages' copy; the sealed texts it holds: ${forged.sealed.length} and ${forged.carried.length} characters`;
});

await step(a, `THE CHAIN NAMES ANOTHER KEY than the one this browser keeps for ${A} (as after the account's signing key was replaced on another device; here the node's answer to the vault's own page is changed on the way, until the passkey is asked for): the page hands what it keeps to nobody. It asks, and wants the passkey, once, before anything is sealed or left with the node, for an app's pages or for the sign-in pages`, async () => {
    let changed = 0;
    const record = (url) => url.host === `vault.${root}` && url.pathname === "/proxy/auth-sig/graphql";
    const passkeyAt = () => a.requests.findIndex((r) => r.method === "GET" && r.url.split(/[?#]/)[0] === `${VAULT}/passkey.html`);
    await a.context.route(record, async (r) => {
        if (passkeyAt() >= 0 || !(r.request().postData() ?? "").includes(`account(name: "${A}")`)) return r.fallback();
        const res = await r.fetch();
        const said = await res.json().catch(() => undefined);
        const account = said?.data?.account;
        // (The account's other key, which is a key and is not its signing key.)
        if (res.status() !== 200 || !account?.active?.key || !account?.owner?.key || account.active.key === account.owner.key) return r.fulfill({ response: res });
        ++changed;
        account.active = { ...account.active, key: account.owner.key };
        return r.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(said) });
    });
    a.requests.length = 0;
    a.log.length = 0;
    let did;
    try {
        did = await openGrantPage(a, wallet, (await forgedRequest()).request, true, (await forgedRequest()).request);
    } finally {
        await a.context.unroute(record);
    }
    check(changed >= 1, `the node's answer was changed ${changed} time(s): the vault's page did not ask it for the account's keys, or was given none`);
    check(
        passkeyAt() >= 0 && prompts(a).get === 1 && prompts(a).create === 0,
        `the chain named another key, and the vault's page handed on what it kept without the passkey: the passkey ${JSON.stringify(prompts(a))}; by way of ${route(a)}; ${inShort(did)}`,
    );
    // WHAT WAS SEALED WAS SEALED AFTER THE PASSKEY: nothing was left with the node before the passkey page was asked for.
    const leftAt = ["key", "signer"].flatMap((slot) => transit(a, slot).filter((r) => r.method === "PUT").map((r) => a.requests.indexOf(r)));
    check(leftAt.length === 2 && leftAt.every((i) => i > passkeyAt()), `sealed one-time keys were left with the node at ${leftAt.join(", ") || "no time"}; the passkey page was asked for at ${passkeyAt()}`);
    check(did.showed[0] === "asked" && !!did.sealed && did.carried?.length === sealedKeyLength(A) && !did.error, `after the passkey: ${inShort(did)}`);
    return `the answer changed ${changed} time(s); asked first, then the passkey, once, then the keys; by way of ${route(a)}`;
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

await step(a, `NO KEY UNDER THE SIGN-IN PAGES, AND THE VISITOR PRESSES "Continue as ${A}" for ${app}: no passkey is asked for. The app's login is owed; the vault's own page shows which app can now use which account, gives ${app}'s pages their keys and hands its frame under the sign-in pages the account's signing key: sealed, once, in the fragment of the sign-in page's address and of no other, in no request, its sealed one-time key left with the node once and taken once. The login is made then, and the visitor arrives signed in`, async () => {
    const before = await vaultKeeps(a);
    check(keysIn(before, SIGN_IN_PAGES).length === 0 && !(await sessionSub(a, app)), `to begin with, under the sign-in pages: ${named(keysIn(before, SIGN_IN_PAGES))}; ${app}'s session is ${await sessionSub(a, app)}`);
    a.grants.length = 0;
    a.requests.length = 0;
    a.visited.length = 0;
    a.log.length = 0;
    const stop = atGrantPage(a);
    try {
        await continueAs(a, A, app);
        await a.page.waitForTimeout(500);
    } finally {
        stop();
    }
    check((await sessionSub(a, app)) === A, `${app}'s session is ${await sessionSub(a, app)}`);
    check(prompts(a).get === 0 && prompts(a).create === 0, `the passkey: ${JSON.stringify(prompts(a))}`);
    check(a.grants.length === 1 && a.grants[0].kind === "shown" && a.grants[0].title === `${app}.${rootName} can now use ${A}`, `the vault's page: ${JSON.stringify(a.grants)}`);
    const keeps = await vaultKeeps(a);
    const under = keysIn(keeps, SIGN_IN_PAGES);
    check(under.length === 1 && under[0].account === A && under[0].epoch === (await epochOf(a, A)), `under the sign-in pages: ${named(under)}`);
    // (And the frame's request is not left waiting there once it was answered.)
    check(!partitionOf(keeps, SIGN_IN_PAGES).some((r) => r.id === "signer-key"), `under the sign-in pages: ${kinds(partitionOf(keeps, SIGN_IN_PAGES))}`);
    check(grantsIn(keeps, APP).length === 1, `under the app's pages: ${JSON.stringify(grantsIn(keeps, APP))}`);
    const carried = carriedSeen(a);
    check(
        carried.length === 1 && carried[0].text.length === sealedKeyLength(A) && carried[0].at.join() === "supervisor/sign-in.html",
        `the sealed signing key seen in addresses: ${JSON.stringify(carried.map((c) => ({ characters: c.text.length, at: c.at })))}; one of ${sealedKeyLength(A)} characters at supervisor/sign-in.html was expected`,
    );
    const forwarding = requestsWith(a, carried[0].text);
    check(forwarding.length === 0, `the sealed signing key was in a request: ${forwarding.map((r) => r.method + " " + r.url.slice(0, 80))}`);
    leftAndTaken(a, "signer", 1);
    check(askedForKey(a).length === 1, `the vault's own page was opened with the sign-in frame's request ${askedForKey(a).length} time(s)`);
    // THE LOGIN WAS MADE ONCE THE VISITOR WAS BACK from the vault's own page, and not before: until then nothing was
    // signed, the app's host was given no session, and nothing was posted to its entering page.
    const back = cameBackAt(a);
    const signedAt = loginsSigned(a);
    const setAt = sessionsSet(a, app);
    const postedAt = posted(a, app).map((r) => a.requests.indexOf(r));
    check(
        back >= 0 && signedAt.length >= 1 && setAt.length >= 1 && postedAt.length >= 1 && [...signedAt, ...setAt, ...postedAt].every((i) => i > back) && postedAt.every((i) => i > signedAt[0]),
        `the visitor was back from the vault's page at request ${back}; a login was signed at ${signedAt.join(", ") || "no time"}; ${app}'s host was given a session at ${setAt.join(", ") || "no time"}; its entering page was posted to at ${postedAt.join(", ") || "no time"}`,
    );
    return `by way of ${route(a)}; "${a.grants[0].title}"; the login was signed after the visitor was back; the signing key is under the sign-in pages again`;
});

await step(a, `NO KEY UNDER THE SIGN-IN PAGES, AND WHAT THE VAULT'S PAGE SEALED FOR THEM CANNOT BE OPENED (its sealed one-time key is taken from the node first by something else, as when the browser did not send it; the visitor has said "Not now" once more, so no session is held for ${app}, and then presses "Continue as ${A}"): the visitor is back from the vault's page with the app's login still owed and no key to make it with. Nothing is signed and nothing is posted to ${app}; the account's passkey is asked for, once, as it was before the sign-in pages were handed a key this way; the visitor arrives signed in, and the signing key is under the sign-in pages`, async (page) => {
    await sessionGone(a, app);
    check((await dropGrantsUnder(a, APP)) === 1, "no copy was under the app's pages to begin with");
    check((await dropKeysUnderSignIn(a)) === 1, "no key was under the sign-in pages to begin with");
    await openedAndDeclined(a, page);
    const chooser = `#view-account:not([hidden]) #acct-list button:has-text("Continue as ${A}")`;
    await page.goto(`${SIGN_IN}?step=account&app=${app}&path=/`);
    await page.waitForSelector(chooser, { timeout: T });
    let stolen = 0;
    const back = (url) => url.host === `supervisor.${root}` && url.pathname === "/sign-in.html" && url.searchParams.get("vg") === "1";
    await a.context.route(back, async (r) => {
        if (stolen === 0) {
            ++stolen;
            await asVault(a, () => fetch("/common/transit/signer/take", { method: "POST" }).then((x) => x.status));
        }
        return r.fallback();
    });
    a.grants.length = 0;
    a.requests.length = 0;
    a.visited.length = 0;
    a.log.length = 0;
    const stop = atGrantPage(a);
    let rest;
    try {
        await page.locator(chooser).first().click({ timeout: T });
        // (Away from the accounts first: where the round comes to rest is asked once it is under way.)
        await page.waitForURL((u) => u.host !== `supervisor.${root}`, { timeout: T });
        rest = await cameToRest(page, app);
        await page.waitForTimeout(500);
    } finally {
        stop();
        await a.context.unroute(back);
    }
    const way = `by way of ${route(a)}; the vault's page: ${a.grants.map((g) => g.kind).join(", then ") || "not seen"}`;
    check(stolen === 1 && transit(a, "signer").filter((r) => r.method === "PUT").length === 1, `the sealed one-time key was left ${transit(a, "signer").filter((r) => r.method === "PUT").length} time(s) and taken first ${stolen} time(s)`);
    check(rest === app && (await sessionSub(a, app)) === A, `the visitor came to rest at ${rest}; ${app}'s session is ${await sessionSub(a, app)}; ${way}`);
    check(prompts(a).get === 1 && prompts(a).create === 0, `the passkey: ${JSON.stringify(prompts(a))}; ${way}`);
    // NOTHING WAS SIGNED, GIVEN OR POSTED TO THE APP BEFORE THE PASSKEY: the login was owed, and a session is not handed over without it.
    const toPasskey = a.requests.findIndex((r) => new URL(r.url).host === `vault.${root}` && new URL(r.url).pathname === "/passkey.html");
    const signedAt = loginsSigned(a);
    const setAt = sessionsSet(a, app);
    const postedAt = posted(a, app).map((r) => a.requests.indexOf(r));
    check(
        toPasskey >= 0 && signedAt.length >= 1 && postedAt.length >= 1 && [...signedAt, ...setAt, ...postedAt].every((i) => i > toPasskey),
        `the passkey page was request ${toPasskey}; a login was signed at ${signedAt.join(", ") || "no time"}; ${app}'s host was given a session at ${setAt.join(", ") || "no time"}; its entering page was posted to at ${postedAt.join(", ") || "no time"}; ${way}`,
    );
    const keeps = await vaultKeeps(a);
    const under = keysIn(keeps, SIGN_IN_PAGES);
    check(under.length === 1 && under[0].account === A && under[0].epoch === (await epochOf(a, A)), `under the sign-in pages: ${named(under)}`);
    check(grantsIn(keeps, APP).length === 1, `under the app's pages: ${JSON.stringify(grantsIn(keeps, APP))}`);
    // (What was sealed and could not be opened passed through the sign-in page's address alone, and was in no request.)
    const carried = carriedSeen(a);
    check(carried.length === 1 && carried[0].at.join() === "supervisor/sign-in.html" && requestsWith(a, carried[0].text).length === 0, `the sealed signing key seen in addresses: ${JSON.stringify(carried.map((c) => ({ characters: c.text.length, at: c.at })))}; in ${carried[0] ? requestsWith(a, carried[0].text).length : 0} request(s)`);
    return `${way}; the passkey once`;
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
    // (What one raise leaves: above the number before, and odd; the next such number, so no more than two above.)
    check(Number(epochNow) > Number(epochBefore) && Number(epochNow) % 2 === 1 && Number(epochNow) - Number(epochBefore) <= 2, `the account's epoch went from ${epochBefore} to ${epochNow}`);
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
    // (The vault's frame under the sign-in pages keeps the account's signing key when the visitor signs out: that is what the sign-out has to take from it.)
    const keptBefore = keysOf(await vaultKeeps(a), A, { own: false });
    check(keptBefore.some((k) => k.endsWith(`@${SIGN_IN_PAGES}`)), `before the sign-out the vault's frames keep of ${A}: ${keptBefore.join("; ") || "no key"}`);
    a.requests.length = 0;
    await signOutEverywhere(a);
    // EVERY PLACE OF THE VAULT'S FRAMES, read after "Sign out": none keeps a signing key of the account's. (The place of
    // the vault's own pages is read further down: what is there stops standing with the epoch, and is deleted by the
    // first page of the vault's that starts.)
    const keptAfter = keysOf(await vaultKeeps(a), A, { own: false });
    check(keptAfter.length === 0, `after "Sign out" the vault's frames still keep of ${A}: ${keptAfter.join("; ")}`);
    check(a.requests.some((r) => r.method === "POST" && r.url === `${VAULT}/common/end-session`), "the vault's host was not asked to end its session");
    check(!(await a.context.cookies(VAULT)).some((c) => c.name.startsWith("__Host-TRANSIT-")), "a value in transit survived the sign-out as a cookie");
    const left = await asVault(a, async () => (await fetch("/common/transit/chosen/take", { method: "POST" })).status);
    check(left === 404, `what was in transit is still there after the sign-out (${left})`);
    const epochNow = Number((await a.context.cookies(VAULT)).find((c) => c.name === `__Host-VE-${A}`)?.value);
    check(epochNow > epochBefore && epochNow % 2 === 1 && epochNow - epochBefore <= 2, `the account's epoch went from ${epochBefore} to ${epochNow}`);
    const stale = grantsIn(await vaultKeeps(a), WALLET);
    check(stale.every((g) => g.epoch < epochNow), `under the wallet's pages: ${JSON.stringify(stale)}`);
    a.log.length = 0;
    a.visited.length = 0;
    // THE QUESTION COMES BEFORE THE PASSKEY (Vault enter/page.ts `beforePasskey`): the page's address is anybody's to
    // write, so where the account's key does not stand the page asks before it sends anyone to their passkey.
    const toPasskey = (p) => p.visited.some((u) => new URL(u).pathname === "/passkey.html" && new URL(u).searchParams.get("do") === "get");
    // (Each time with a request for the sign-in pages' own copy in the address too, as any page can write one: the
    // account's signing key is sealed for nobody before the passkey either.)
    const did = await openGrantPage(a, wallet, (await forgedRequest()).request, false, (await forgedRequest()).request);
    check(did.showed.join() === "asked" && did.sealed === null && did.carried === null && did.error === "declined", `declined: ${inShort(did)}`);
    check(!toPasskey(a) && prompts(a).get === 0, `declined, and the passkey was used all the same: ${JSON.stringify(prompts(a))}; ${route(a)}`);
    // (A page of the vault's has started since the sign-out: no place of the vault's keeps a signing key of the account's now, its own pages' place neither.)
    const keptAnywhere = keysOf(await vaultKeeps(a), A);
    check(keptAnywhere.length === 0, `signed out, and after a page of the vault's started the vault still keeps of ${A}: ${keptAnywhere.join("; ")}`);
    // Told yes: what the vault's own pages kept does not stand, so the passkey is what brings it back, before anything
    // is handed over. (With a key that stood, the page would hand the keys over on the yes alone.)
    a.log.length = 0;
    const again = await openGrantPage(a, wallet, (await forgedRequest()).request, true, (await forgedRequest()).request);
    check(toPasskey(a), `told yes, the vault's page did not ask for the passkey: ${route(a)}`);
    check(prompts(a).get === 1 && prompts(a).create === 0, `told yes: the passkey: ${JSON.stringify(prompts(a))}`);
    check(again.showed[0] === "asked" && !!again.sealed && again.carried?.length === sealedKeyLength(A) && !again.error, `told yes: ${inShort(again)}`);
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
    // (The account's first epoch, as the vault's host keeps it: an even number, nothing having raised it.)
    const firstEpoch = await epochOf(b, B);
    check(placed.length === 1 && placed[0].app === "home" && placed[0].epoch === firstEpoch && firstEpoch % 2 === 0, `under Home's pages: ${JSON.stringify(placed)} (the epoch is ${firstEpoch})`);
    return `the vault's page ${b.grants.map((g) => g.kind).join(", then ")}; by way of ${route(b)}`;
});

// AN APP NAMED BY ANOTHER NAME THAN THE ONE IT IS SIGNED IN UNDER. The sign-in page reads the app's name out of its
// address; the name the account is signed in under is found after that, and is not always the same: a name whose
// host the node answers from another app's is signed in under the app that serves it (by the node's answer alone:
// the sign-in pages give no name another's standing). The tab's record of the round has the second name, the address
// the first: a return is the round's by its address (sign-in/enter.ts `returnsTo`), and what follows it is done for
// the app of the record (main.ts `resumeHandOver`).
// (`www` IS ENTERED AS NOBODY UNTIL THE VISITOR CHOOSES, as any app is: sign-in/device.ts `accountFor`. So the step
// below comes to the accounts first, where the page's own address has the name of the app that serves, and the
// visitor presses. A RETURN AT AN ADDRESS WHOSE NAME IS NOT THE RECORD'S IS NO LONGER WALKED HERE: that needs a name
// the node answers from an app that is entered with no question. sign-in/enter.test.ts holds the rule itself.)
/** A document of the sign-in pages' host that is no page of theirs: for what only that host can read or ask. */
const underSignIn = async (p, fn, arg) => {
    const tab = await p.context.newPage();
    try {
        await tab.goto(`${SIGN_IN_PAGES}/assets/nothing-here`);
        return await tab.evaluate(fn, arg);
    } finally {
        await tab.close();
    }
};
/**
 * The network's name, as the node says it to somebody signed in. (This is the walk's own question, in text. The
 * sign-in page asks the same service under the same session with a prepared query at its `/pql`, and reads the status.)
 */
const networkName = (p) =>
    underSignIn(
        p,
        async (branding) => {
            const session = JSON.parse(localStorage.getItem("psibase.guest-session.v1") ?? "null");
            const res = await fetch(`${branding}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql", Authorization: `Bearer ${session?.token}` }, body: "{ networkName }" });
            return res.ok ? (await res.json()).data?.networkName : undefined;
        },
        `${S}://branding.${root}`,
    );
/** The app whose host the node answers `name`'s host from (as the sign-in page finds it: destination.ts `resolveAppOrigin`). */
const answeredFrom = (p, name) => underSignIn(p, async (address) => new URL((await fetch(address)).url).host.split(".")[0], `${S}://${name}.${root}/common/rootdomain`);
/** Which account the sign-in pages' record has each app entered as (for a line of the run). */
const enteredAs = async (p) => (await underSignIn(p, () => JSON.parse(localStorage.getItem("psibase.accounts.v1") ?? "null")))?.apps ?? {};
await step(b, `THE SIGN-IN PAGE'S ADDRESS NAMES THE APP BY A NAME WHOSE HOST THE NODE ANSWERS FROM ANOTHER'S: the network's own name, answered from the front page's (www). The front page's entering page sends the visitor to the sign-in page, and the name in that address is changed on the way; no key is kept under the sign-in pages (deleted, as when the browser drops what a framed page stored). The sign-in page takes the app for www and asks which account, as for any app nobody chose one for; the visitor presses "Continue as ${B}". The page owes www's login, and its frame's request goes with the visitor, so the page itself finishes the return from the vault's own page: the vault's own page is come by once, the login is made, and the visitor arrives at the front page signed in as ${B}`, async () => {
    const network = await networkName(b);
    check(typeof network === "string" && /^[a-z][a-z0-9-]*$/.test(network) && network !== "www", `the network's name, as the node says it: ${JSON.stringify(network)}`);
    const from = await answeredFrom(b, network);
    check(from === "www", `this step is written for a node that answers the host named after the network from the front page's; this one answers it from ${from}'s`);
    await dropKeysUnderSignIn(b);
    b.grants.length = 0;
    b.requests.length = 0;
    b.visited.length = 0;
    b.log.length = 0;
    // THE NAME IN THE ADDRESS, CHANGED ON THE WAY from the entering page to the sign-in page (the address is the
    // entering page's in everything else: its request, and its word that it was the one that sent the visitor).
    let renamed = 0;
    const fromFront = (url) => url.host === `supervisor.${root}` && url.pathname === "/sign-in.html" && url.searchParams.get("app") === "www" && url.searchParams.get("via") === "enter" && !url.searchParams.has("vg");
    await b.context.route(fromFront, (r) => {
        const url = new URL(r.request().url());
        url.searchParams.set("app", network);
        ++renamed;
        return r.fulfill({ status: 302, headers: { location: url.href } });
    });
    const stop = atGrantPage(b);
    let asked;
    let named;
    let rest;
    try {
        await b.page.goto(`${S}://www.${root}/common/enter?path=%2F`);
        // NOBODY CHOSE AN ACCOUNT FOR www: the round comes to the accounts, and goes on at the visitor's press.
        // (A round that does not come to rest is said below.)
        asked = await cameToRest(b.page, "www", 30000).catch(() => STILL_GOING);
        if (asked === "the accounts") {
            named = new URL(b.page.url()).searchParams.get("app");
            await b.page.locator(`#view-account:not([hidden]) #acct-list button:has-text("Continue as ${B}")`).first().click({ timeout: T });
            // (Away from the accounts first: where the round comes to rest is asked once it is under way.)
            await b.page.waitForURL((u) => u.host !== `supervisor.${root}`, { timeout: T });
            rest = await cameToRest(b.page, "www", 30000).catch(() => STILL_GOING);
            await b.page.waitForTimeout(500);
        }
    } finally {
        stop();
        await b.context.unroute(fromFront);
    }
    const underName = b.visited.filter((u) => pageOf(u) === "supervisor/sign-in.html" && new URL(u).searchParams.get("app") === network).length;
    const byVault = b.visited.filter((u) => pageOf(u) === "vault/grant.html").length;
    const after = await enteredAs(b);
    const saw = `the network's name is "${network}", answered from ${from}'s; the name was changed ${renamed} time(s), and the sign-in page was at an address that says "${network}" ${underName} time(s); with no press the round came to ${asked}, where the page's address names ${JSON.stringify(named)}; after the press it came to rest at ${rest}, by the vault's own page ${byVault} time(s): ${route(b).slice(0, 400)}; the sign-in pages' record has www entered as ${JSON.stringify(after.www)} and "${network}" as ${JSON.stringify(after[network])}; the passkey: ${JSON.stringify(prompts(b))}`;
    check(renamed >= 1 && underName >= 1, `the sign-in page was not opened at an address that names the app "${network}": ${saw}`);
    check(asked === "the accounts", `www was entered, or the round went elsewhere, before anybody chose an account for it: ${saw}`);
    check(askedForKey(b).length >= 1, `the vault's own page was opened with the sign-in frame's request ${askedForKey(b).length} time(s): the round was not one the page finishes itself`);
    check(rest === "www" && byVault === 1, `named "${network}" in the address, the round did not come to rest at the front page by the vault's own page once: ${saw}`);
    check((await sessionSub(b, "www")) === B, `the front page's session is ${await sessionSub(b, "www")}`);
    check(prompts(b).create === 0 && prompts(b).get === 0, `the passkey: ${JSON.stringify(prompts(b))}`);
    return saw;
});

// A RETURN OF A PAGE'S OWN MAKING. While the visitor is on the vault's own page, a page that holds the window can send
// it to the sign-in page's address with the marks of a return in it and a text of its own in the fragment. The
// sign-in page takes a return for its round's only at the very address the vault's page was asked to come back to,
// and takes from the fragment only what has a grant's form (sign-in/enter.ts `returnsTo`, `readReturn`).
await step(b, `A RETURN OF A PAGE'S OWN MAKING, while the vault's own page asks (${B} has been in ${app}; its own session is gone, the sign-in pages hold the one they made for it and keep no key, so their frame's request goes with the visitor and the page itself finishes the return). (a) The window is sent to the sign-in page at an address that is not the one the round asked to come back to (one word more in it), with the marks of a return and a made-up text: it is not taken for the round's return; nothing is posted to ${app}, and the visit goes on as any other, to the vault's question. (b) It is sent to the round's own address with a text that is no grant's (it would put a field of its own in the entering page's address): nothing of that text is in any address or request`, async () => {
    const entering = atGrantPage(b);
    try {
        await continueAs(b, B, app);
    } finally {
        entering();
    }
    check((await sessionSub(b, app)) === B, `to begin with ${app}'s session is ${await sessionSub(b, app)}`);
    await sessionGone(b, app);
    await dropGrantsUnder(b, APP);
    await dropKeysUnderSignIn(b);
    b.grants.length = 0;
    b.requests.length = 0;
    b.visited.length = 0;
    b.log.length = 0;
    const waits = async () => keyThingsUnderSignIn(await vaultKeeps(b)).some((r) => r.id === "signer-key");
    /** The address the vault's page, now showing its question, was asked to come back to. (And a request of the sign-in frame's is on its way with the visitor, and waits.) */
    const atQuestion = async () => {
        const asked = await questionShown(b);
        check(asked === `Let ${app}.${rootName} use ${B}?`, `the vault's page did not ask: it says "${asked}"`);
        const at = new URL(b.page.url());
        check(at.searchParams.has("signer") && (await waits()), `the round ${at.searchParams.has("signer") ? "carries" : "does not carry"} a request of the sign-in frame's; one ${(await waits()) ? "waits" : "does not wait"} under the sign-in pages`);
        return at.searchParams.get("return");
    };
    const grantPages = () => b.visited.filter((u) => pageOf(u) === "vault/grant.html").length;
    /** Sends the window where a page that held it could, and waits for what follows: the made-up text in an address of the app's, or the vault's question once more. */
    const sent = async (address, text) => {
        const before = grantPages();
        await b.page.goto(address);
        for (const end = Date.now() + T; ; ) {
            if (b.visited.some((u) => new URL(u).host === `${app}.${root}` && decodeURIComponent(u).includes(text))) return "the made-up text reached an address of the app's";
            if (grantPages() > before && (await b.page.locator("#act:not([hidden]):not([disabled])").count().catch(() => 0)) > 0) return "the vault's question again";
            if (Date.now() > end) throw new Error(`after the made-up return nothing followed; at ${b.page.url().split(/[?#]/)[0]}`);
            await b.page.waitForTimeout(150);
        }
    };
    const nothingOf = (text, what) => {
        const inAddress = b.visited.filter((u) => new URL(u).host !== `supervisor.${root}` && decodeURIComponent(u).includes(text)).map(pageOf);
        check(inAddress.length === 0 && requestsWith(b, text).length === 0, `${what}: the made-up text was in the address of ${inAddress.join(", ") || "no page"} and in ${requestsWith(b, text).length} request(s)`);
    };
    await b.page.goto(`${APP}/`);
    // (a) NOT THE ROUND'S ADDRESS: one word more in it.
    const first = new URL(await atQuestion());
    first.searchParams.set("more", "1");
    first.searchParams.set("vg", "1");
    const madeUp = `made-up.${rand()}`;
    first.hash = `vg=${madeUp}`;
    const postedBefore = posted(b, app).length;
    const thenA = await sent(first.href, madeUp);
    check(thenA === "the vault's question again" && posted(b, app).length === postedBefore, `(a) a return at another address than the round's: ${thenA}; posted to ${app}'s entering page ${posted(b, app).length - postedBefore} time(s)`);
    nothingOf(madeUp, "(a)");
    // (b) THE ROUND'S OWN ADDRESS, AND A TEXT THAT IS NO GRANT'S.
    const second = new URL(await atQuestion());
    second.searchParams.set("vg", "1");
    const field = `more${rand()}`;
    second.hash = `vg=x%26${field}%3D1`;
    const thenB = await sent(second.href, `${field}=1`);
    check(thenB === "the vault's question again", `(b) a text that is no grant's at the round's own address: ${thenB}`);
    nothingOf(field, "(b)");
    await b.page.goto("about:blank");
    return `(a) ${thenA}, nothing posted; (b) ${thenB}, nothing of the text in any address or request; by way of ${route(b)}`;
});

await step(b, `SIGNED OUT WHILE THE VAULT'S OWN PAGE ASKS, AND THEN "YES" (an app's keys): the vault's page, opened for ${app} as ${B} by an address alone, asks; in a second tab ${B} is signed out of this browser; the question in the first tab is then answered yes. Nothing is handed over on that yes: no sealed text comes back, for ${app}'s pages or for the sign-in pages; nothing is left with the node; nothing is placed under ${app}'s pages; the key the vault's own pages kept is gone; and the account's passkey is asked for`, async () => {
    const epochBefore = await epochOf(b, B);
    const ownBefore = keysOf(await vaultKeeps(b), B).filter((k) => k.endsWith(" in psibase-vault"));
    check(ownBefore.length === 1, `to begin with the vault's own pages keep of ${B}: ${ownBefore.join("; ") || "no key"}`);
    b.grants.length = 0;
    b.requests.length = 0;
    b.visited.length = 0;
    b.log.length = 0;
    const back = `${SIGN_IN}?${new URLSearchParams({ step: "manage", app, path: "/" })}`;
    // (With a request for the sign-in pages' own copy in the address too, as any page can write one.)
    const address = new URLSearchParams({ account: B, app, enter: (await forgedRequest()).request, owner: "0", active: "0", return: back, signer: (await forgedRequest()).request });
    await b.page.goto(`${VAULT}/grant.html?${address}`);
    const asked = await questionShown(b);
    check(asked === `Let ${app}.${rootName} use ${B}?`, `the vault's page did not ask: it says "${asked}"`);
    await signOutInSecondTab(b);
    const epochNow = await epochOf(b, B);
    check(epochNow > epochBefore && epochNow % 2 === 1 && epochNow - epochBefore <= 2, `the sign-out in the second tab took ${B}'s epoch from ${epochBefore} to ${epochNow}`);
    // (What the sign-out leaves in the vault's own place, which it cannot reach: the key, from before it.)
    const ownAtYes = keysOf(await vaultKeeps(b), B).filter((k) => k.endsWith(" in psibase-vault"));
    await passkeysAnswer(b, false);
    try {
        const still = ((await b.page.textContent("#title")) ?? "").trim();
        check(still === asked, `after the sign-out the first tab says "${still}"`);
        await b.page.click("#act");
        const then = await afterTheYes(b);
        // (Where the visitor is back, what the round left is read once the page has been there a moment.)
        if (then === BACK_WITHOUT) await b.page.waitForTimeout(1000);
        const keeps = await vaultKeeps(b);
        const saw = `at the yes the vault's own pages kept of ${B}: ${ownAtYes.join("; ") || "no key"} (the epoch: ${epochBefore} -> ${epochNow}); after it: ${then}, by way of ${route(b)}; the passkey: ${JSON.stringify(prompts(b))}; ${handedOver(b, keeps, B, app)}`;
        check(then === AT_THE_PASSKEY && pageOf(b.page.url()) === "vault/passkey.html" && prompts(b).get === 1 && prompts(b).create === 0, `signed out while the page asked, then told yes, and the passkey was not what came next: ${saw}`);
        check(sealedSeen(b).length === 0 && carriedSeen(b).length === 0 && leftSealed(b).length === 0, `signed out while the page asked, then told yes, and something was sealed with no passkey: ${saw}`);
        check(grantsIn(keeps, APP).length === 0 && keysIn(keeps, SIGN_IN_PAGES).length === 0, `signed out while the page asked, then told yes, and something was placed with no passkey: ${saw}`);
        check(keysOf(keeps, B).length === 0, `signed out while the page asked, then told yes, and the vault still keeps a signing key of ${B}'s from before the sign-out: ${saw}`);
        return saw;
    } finally {
        await b.page.goto("about:blank").catch(() => undefined);
        await passkeysAnswer(b, true);
    }
});

const d = await visitor("D");
await step(d, `SIGNED OUT WHILE THE VAULT'S OWN PAGE ASKS, AND THEN "YES" (the sign-in pages' own copy): ${D} signs up and enters ${app}. Then ${app}'s own session is gone, nothing is kept under its pages or under the sign-in pages (deleted, as when the browser drops what a framed page stored), and ${D} has said "Not now" to the vault's page once, which took the sign-in pages' login for ${app} back. ${app} is opened again: its login is owed, the sign-in page goes on as ${D} with its frame's request, and the vault's own page asks. In a second tab ${D} is signed out of this browser, and the request the frame kept waiting goes with that. The question in the first tab is then answered yes. Nothing is handed over on that yes: nothing is sealed, for ${app}'s pages or for the sign-in pages; nothing is left with the node; no login is signed and ${app}'s host is given no session at any time in the round; nothing is kept under the sign-in pages; the key the vault's own pages kept is gone; and the account's passkey is asked for`, async () => {
    const signingUp = atGrantPage(d);
    try {
        await d.page.goto(`${WALLET}/`);
        await welcome(d.page);
        await d.page.click(PROVIDER);
        // (As far as Home, where a sign-up ends, in the vault's window: `d.page` from there.)
        await carryOn(d, D, { host: `home.${root}` });
        await arrived(d.page, "home");
    } finally {
        signingUp();
    }
    // (Into the app once, pressed: the sign-in page remembers the account for it. Then a round with nothing left
    // under the pages in which the visitor says "Not now": the sign-in pages' login for the app is taken back, so
    // the round after it owes one.)
    const entering = atGrantPage(d);
    try {
        await continueAs(d, D, app);
    } finally {
        entering();
    }
    await sessionGone(d, app);
    await dropGrantsUnder(d, APP);
    await dropKeysUnderSignIn(d);
    await openedAndDeclined(d, d.page);
    const before = await vaultKeeps(d);
    const ownBefore = keysOf(before, D).filter((k) => k.endsWith(" in psibase-vault"));
    check(keysIn(before, SIGN_IN_PAGES).length === 0 && ownBefore.length === 1 && !(await sessionSub(d, app)), `to begin with, under the sign-in pages: ${named(keysIn(before, SIGN_IN_PAGES))}; the vault's own pages keep of ${D}: ${ownBefore.join("; ") || "no key"}; ${app}'s session is ${await sessionSub(d, app)}`);
    const epochBefore = await epochOf(d, D);
    d.grants.length = 0;
    d.requests.length = 0;
    d.visited.length = 0;
    d.log.length = 0;
    await d.page.goto(`${APP}/`);
    const asked = await questionShown(d);
    check(asked === `Let ${app}.${rootName} use ${D}?`, `the vault's page did not ask: it says "${asked}"`);
    // The round is the one whose login is owed, with the frame's request on its way: nothing signed, no session given, and the request waits under the sign-in pages.
    const waits = async () => partitionOf(await vaultKeeps(d), SIGN_IN_PAGES).some((r) => r.id === "signer-key");
    check(askedForKey(d).length === 1 && (await waits()), `the vault's own page was opened with the sign-in frame's request ${askedForKey(d).length} time(s); that request ${(await waits()) ? "waits" : "does not wait"} under the sign-in pages`);
    check(loginsSigned(d).length === 0 && sessionsSet(d, app).length === 0, `on the way to the vault's page a login was signed ${loginsSigned(d).length} time(s) and ${app}'s host given a session ${sessionsSet(d, app).length} time(s)`);
    await signOutInSecondTab(d);
    const epochNow = await epochOf(d, D);
    check(epochNow > epochBefore && epochNow % 2 === 1 && epochNow - epochBefore <= 2, `the sign-out in the second tab took ${D}'s epoch from ${epochBefore} to ${epochNow}`);
    // (Whether the request the frame kept waiting went with the sign-out: read now, said with the rest, held last.)
    const waitsStill = await waits();
    const ownAtYes = keysOf(await vaultKeeps(d), D).filter((k) => k.endsWith(" in psibase-vault"));
    await passkeysAnswer(d, false);
    try {
        const still = ((await d.page.textContent("#title")) ?? "").trim();
        check(still === asked, `after the sign-out the first tab says "${still}"`);
        await d.page.click("#act");
        const then = await afterTheYes(d);
        // (Where the visitor is back with no passkey asked for, the round is let come to rest before what it left is read.)
        const rest = then === BACK_WITHOUT ? await cameToRest(d.page, app, 30000).catch(() => STILL_GOING) : "";
        const keeps = await vaultKeeps(d);
        const session = await sessionSub(d, app);
        const saw = `at the yes the vault's own pages kept of ${D}: ${ownAtYes.join("; ") || "no key"} (the epoch: ${epochBefore} -> ${epochNow}), and the request the frame kept waiting ${waitsStill ? "still waited" : "was gone"}; after it: ${then}${rest ? `, and came to rest at ${rest}` : ""}, by way of ${route(d)}; the passkey: ${JSON.stringify(prompts(d))}; logins signed: ${loginsSigned(d).length}; ${app}'s host given a session ${sessionsSet(d, app).length} time(s), its session is ${session ?? "nobody's"}; ${handedOver(d, keeps, D, app)}`;
        check(then === AT_THE_PASSKEY && pageOf(d.page.url()) === "vault/passkey.html" && prompts(d).get === 1 && prompts(d).create === 0, `signed out while the page asked, then told yes, and the passkey was not what came next: ${saw}`);
        check(sealedSeen(d).length === 0 && carriedSeen(d).length === 0 && leftSealed(d).length === 0, `signed out while the page asked, then told yes, and something was sealed with no passkey: ${saw}`);
        check(loginsSigned(d).length === 0 && sessionsSet(d, app).length === 0 && !session, `signed out while the page asked, then told yes, and ${app} was signed in to with no passkey: ${saw}`);
        check(grantsIn(keeps, APP).length === 0 && keyThingsUnderSignIn(keeps).length === 0, `signed out while the page asked, then told yes, and something was placed with no passkey: ${saw}`);
        check(keysOf(keeps, D).length === 0, `signed out while the page asked, then told yes, and the vault still keeps a signing key of ${D}'s from before the sign-out: ${saw}`);
        check(!waitsStill, `after "Sign out" the request the sign-in pages' frame made for ${D}'s signing key still waited under the sign-in pages: ${saw}`);
        return saw;
    } finally {
        await d.page.goto("about:blank").catch(() => undefined);
        await passkeysAnswer(d, true);
    }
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

// HOME'S OWN PAIR (gofractally/psibase#2905). The two cases above, with the wallet IN HOME: the copy of the keys goes,
// and the vault is locked, WHILE HOME'S PAGE STANDS at the wallet, with no load of Home's address between the change
// and the press (a load in that state is put right by the dock itself, quietly, before anything is pressed:
// gofractally/psibase#3208). The vault's frame reads its store at every call (Vault ui keystore.ts `signWithKept`),
// so the call that follows the change finds no key that stands.
// THE RULE the pair is held to (Home ui key-round.ts): this device and the network agree on the account, this device
// has no key to sign with, so the transaction is not sent and Home takes the tab BY ITSELF, once for the account, by
// its own round to the sign-in page, and brings it back to the same place with keys that stand.
// THE ROUND SAYS ITS CAUSE AND CARRIES THE FRAME'S REQUEST, AND THE VAULT'S OWN PAGE ASKS ONLY WHERE IT MUST
// (gofractally/psibase#3359; Supervisor ui sign-in/key-again.ts, sign-in/quiet-entry.ts rule 5, Vault ui
// enter/again.ts): where the grant stands (1: the vault is open, and its own record says Home was given this account
// at the epoch that stands) the keys are given again with NO "Let home… use <account>?"; where the vault was locked
// (2: its own copy needs the passkey in this visit, and the lock moved the epoch) the question IS shown, once.
// AND IN THE SAME TAB AFTERWARDS: a round that went well buys the next one (the copy goes again, the vault is locked
// again: the tab is taken by itself again); a round the person LEFT buys none (Home's note, with ONE press, and that
// press makes the round whenever it is made); and a `relogin=<name>` address typed by hand asks for nothing.
// EACH STEP TELLS WHAT COMES AS IT IS FOUND (the tab taken by itself and by which address, Home's note with its
// presses, sent, or nothing), whatever that is, and the step after them holds all against the rule: so one run
// shows every one even where the first is not as the rule says. Each of the pair has a visitor of its own, signed up
// here: a passkey copied to another tab does not give its secret there, and the locked vault needs it.
/** What of Home's own pair was not as the rule says, each said by its step as it was found. */
const notAsRuled = [];
/**
 * THE SECOND KEY ROUND INSIDE THE EIGHT SECONDS (step "1 AGAIN"): whether this take held it (`held`: the round came
 * inside them by the sign-in page's own notes, and "no login is signed on the way" was judged), and where it did
 * not, why. The walk's last lines say NOT REACHED of it where it was not held.
 */
const secondRound = { held: false, why: 'the step "1 AGAIN" was not walked' };
/** A visitor signs up; the sign-up ends in Home, in the vault's window, which is the visitor's page from there. */
const signedUpInHome = async (p, name) => {
    const signingUp = atGrantPage(p);
    try {
        await p.page.goto(`${WALLET}/`);
        await welcome(p.page);
        await p.page.click(PROVIDER);
        await carryOn(p, name, { host: `home.${root}` });
        await arrived(p.page, "home");
    } finally {
        signingUp();
    }
    check((await sessionSub(p, "home")) === name, `Home's session is ${await sessionSub(p, "home")}`);
};
/**
 * TO BEGIN WITH, for each of the pair: the wallet's "Issue" page in Home, a copy of the account's keys under Home's
 * pages that stands, nobody kept as taken in Home's tab, and a token created there: this device signs in Home.
 * Gives the wallet's page, where it is, and how many tokens its list has.
 */
const signsInHome = async (p, name) => {
    const { page, inHome } = await toIssueInHome(p);
    const first = grantsIn(await vaultKeeps(p), HOME);
    check(first.length === 1 && first[0].app === "home" && first[0].epoch === (await epochOf(p, name)), `to begin with, under Home's pages: ${JSON.stringify(first)} (the epoch is ${await epochOf(p, name)})`);
    check((await keyMarks(p.page)).length === 0, `to begin with, Home's tab keeps ${JSON.stringify(await keyMarks(p.page))} as taken to the passkey`);
    const n = (await tokens(page)).length;
    p.log.length = 0;
    p.visited.length = 0;
    await createToken(page);
    await madeInHome(p, page, n, `"Create token" pressed in Home to begin with`);
    check(prompts(p).get === 0 && prompts(p).create === 0, `to begin with, the passkey: ${JSON.stringify(prompts(p))}`);
    await page.locator("#create-precision").waitFor({ timeout: T });
    return { page, inHome, n: (await tokens(page)).length };
};
/**
 * THE CHANGE WAS MADE UNDER THE STANDING PAGE (`changed`: when): what Home's page does BY ITSELF in the 3 s after it,
 * before anything is pressed; and, where it did nothing, "Create token" is pressed and what comes of that
 * (`whatComes`). Gives what came, whether it came before the press, and, where the press was made, the walk's own
 * clock as it was (`pressedAt`).
 */
const afterTheChange = async (p, page, inHome, n, changed) => {
    const unasked = await whatComes(p, page, inHome, n, { since: changed, within: 3000 });
    if (unasked.kind !== "nothing") return { came: unasked, pressed: false };
    check(atHome(p.page) && p.visited.length === 0, `in the 3 s after the change the tab went by ${route(p)} and is at ${p.page.url()}`);
    const pressedAt = Date.now();
    await createToken(page);
    return { came: await whatComes(p, page, inHome, n), pressed: true, pressedAt };
};
/**
 * THE CHANGE WAS MADE UNDER THE STANDING PAGE, AND "Create token" IS PRESSED AT ONCE: with no look first at what
 * Home's page does by itself (`afterTheChange` has that look, and its 3 s). For the step whose round is to come to
 * the sign-in page inside the eight seconds after the tab was last sent into Home. Gives what came (`atOnce`: so).
 */
const pressedAtOnce = async (p, page, inHome, n) => {
    check(atHome(p.page) && p.visited.length === 0, `before anything was pressed the tab went by ${route(p)} and is at ${p.page.url()}`);
    await createToken(page);
    return { came: await whatComes(p, page, inHome, n), pressed: true, atOnce: true };
};
/** What a step of the pair found, in words: what came and when, and what stands afterwards. */
const foundSaid = async (p, page, n, { came, pressed, atOnce }) => {
    const placed = grantsIn(await vaultKeeps(p), HOME);
    return `${atOnce ? `"Create token" WAS PRESSED AT ONCE AFTER THE CHANGE, with no look first: ` : pressed ? `IN THE 3 s AFTER THE CHANGE Home's page did nothing by itself. AFTER "Create token" WAS PRESSED: ` : "BEFORE ANYTHING WAS PRESSED, in the 3 s after the change: "}${comesSaid(came)}; the vault's page on the way into an app: ${p.grants.map((g) => `${g.kind} "${g.title}"`).join(", ") || "not seen"}; the passkey: ${JSON.stringify(prompts(p))}; under Home's pages now: ${named(placed)}; Home's tab keeps ${atHome(p.page) ? JSON.stringify(await keyMarks(p.page)) : "(the tab is not in Home)"} as taken; the wallet lists ${(await tokens(page).catch(() => [])).length} token(s), ${n} before`;
};

/**
 * THE COPY UNDER HOME'S PAGES GOES WHILE HOME'S PAGE STANDS AT THE WALLET (`at`: the wallet's page in Home), AND
 * "Create token" IS PRESSED. What comes is told as it is found and held against the rule; what was not as the rule
 * says is noted under `which`. Gives the step's words.
 *
 * SAID OF EVERY SUCH ROUND, whichever step makes it, and held only as `inside` has it below: how many logins were
 * signed on the way into Home (`loginsOnTheWay`), how often Home's host was given a session or had one taken back,
 * and whether the round came to the sign-in page inside the eight seconds after the tab was last sent into Home
 * (`roundCame`, the page's own notes).
 *
 * `inside`: THIS IS THE ROUND THAT IS TO COME INSIDE THOSE EIGHT SECONDS (gofractally/psibase#3394). "Create token" is
 * pressed at once (`pressedAtOnce`), and WHERE THE PAGE'S NOTES SAY THE ROUND CAME INSIDE, ONE THING MORE IS HELD: NO
 * LOGIN WAS SIGNED ON THE WAY. The sign-in page lets a key round through there with nothing ended, where the pages
 * before that issue took it for the app sending the tab back, ended Home's session and had a login signed anew: on
 * the screen the two are the same, and the login is what tells them apart. WHERE THE NOTES SAY OUTSIDE, OR CANNOT BE
 * READ, THAT IS NOT HELD: the step says NOT REACHED, and so do the walk's last lines (`secondRound`).
 */
const copyGoes = async (p, name, { page, inHome }, which, { inside = false } = {}) => {
    const n = (await tokens(page)).length;
    p.log.length = 0;
    p.visited.length = 0;
    p.grants.length = 0;
    p.requests.length = 0;
    // (THE INSTRUMENT, as it stands before the copy goes: when the sign-in page last sent this tab into Home.)
    const notesBefore = await signInNotes(p.page, "home").catch(() => undefined);
    const began = Date.now();
    const stop = atGrantPage(p);
    let found;
    try {
        const gone = await dropGrantsUnder(p, HOME);
        check(gone === 1, `${gone} copies were under Home's pages`);
        found = inside ? await pressedAtOnce(p, page, inHome, n) : await afterTheChange(p, page, inHome, n, Date.now());
    } finally {
        stop();
    }
    const { came, pressed } = found;
    // (Counted and read as the round ends, before anything more is done in Home.)
    const onTheWay = loginsOnTheWay(p, "home");
    const sessions = sessionsSet(p, "home").length;
    const round = await roundCame(p.page, "home", notesBefore, began);
    const said = `${await foundSaid(p, page, n, found)}; logins signed on the way, before a session was posted into Home: ${onTheWay.before} (after it: ${onTheWay.after}); Home's host was given a session, or had one taken back, ${sessions} time(s); ${round.said}`;
    let not;
    try {
        check(pressed, "Home's page moved by itself before anything was pressed");
        check(came.kind === "taken", "the tab was not taken by itself");
        check(came.docks, "the tab was taken by another address than the dock's own round");
        // The frame under Home's pages holds nothing: the round's address says so.
        check(came.asked.why === "no-key", `the round's address says its cause as ${JSON.stringify(came.asked.why)}, and the copy of the keys is what went`);
        check(came.back, "the tab did not come back to the same place in Home");
        // The round's address carries the request the vault's frame under Home's pages made.
        check(/^[A-Za-z0-9_-]{111}$/.test(came.enter), `the frame's request in the round's address is ${came.enter.length} characters`);
        // NO QUESTION WHERE THE GRANT STANDS (gofractally/psibase#3359): the vault is open, and its own record says
        // Home was given this account at the epoch that stands, so its own page gives Home's pages their keys again
        // and asks nothing. (BEFORE THE MEND IT ASKED: this walk's run on the package set before it, the take called
        // 2c, read `asked "Let home.<network> use <account>?"` at this place, and the step held that question then.)
        const questions = p.grants.filter((g) => g.kind === "asked");
        check(questions.length === 0, `the vault's own page ASKED on the way, where the grant stands: ${questions.map((g) => `"${g.title}"`).join(", ")}`);
        // And no passkey: the vault is open.
        check(prompts(p).get === 0 && prompts(p).create === 0, "the passkey was asked for");
        const placed = grantsIn(await vaultKeeps(p), HOME);
        check(placed.length === 1 && placed[0].app === "home", "no copy for Home is under Home's pages after the round");
        // ONCE BY ITSELF: Home's tab keeps the account as taken, until this device signs for it.
        check((await keyMarks(p.page)).includes(name), "Home's tab does not keep the account as taken after the round");
        await doneAgainInHome(p, page, name, n);
    } catch (err) {
        not = String(err?.message ?? err).split("\n")[0];
    }
    // THE ROUND INSIDE THE EIGHT SECONDS: NO LOGIN WAS SIGNED ON THE WAY. Judged where the round was as the rule says
    // in all the rest (what is not is said by its own line above), and only where the page's notes say it came inside.
    let reached = "";
    if (inside && !not) {
        if (round.inside === true) {
            secondRound.held = true;
            try {
                check(onTheWay.before === 0, `a login was signed ${onTheWay.before} time(s) on the way, before the session was posted into Home, in a round that came inside the eight seconds after the tab was last sent there: Home's session was ended for a login made anew, in a round nobody pressed for`);
            } catch (err) {
                not = String(err?.message ?? err).split("\n")[0];
            }
        } else {
            secondRound.why = round.inside === false ? "this take's round came to the sign-in page OUTSIDE them, by the page's own notes" : "whether this take's round came inside them could not be said: the sign-in page's notes could not be read";
            reached = ` NOT REACHED: the second key round INSIDE the eight seconds (${secondRound.why}): that no login is signed on the way is NOT HELD by this take, and what is said above is of a key lost later than that.`;
        }
    } else if (inside) secondRound.why = `the round was not as the rule says before that was judged (${not})`;
    if (not) notAsRuled.push(`${which}: ${not}`);
    return `${said}. ${not ? `NOT AS THE RULE SAYS: ${not}` : `AS THE RULE SAYS; and done again in Home: the token is created, the passkey not asked for, and Home let its mark go${inside && !reached ? "; and no login was signed on the way, the round having come inside the eight seconds" : ""}`}${reached}`;
};
/** Where a step that follows another IN THE SAME TAB cannot begin as it must: said, noted under `which`, and nothing of it is walked. */
const notBegun = (which, why) => {
    notAsRuled.push(`${which}: NOT WALKED: ${why}`);
    return `NOT WALKED: ${why}`;
};
/** Whether a step noted something under a name that begins with `which`. */
const notedUnder = (which) => notAsRuled.some((said) => said.startsWith(which));

/** The supervisor's frame under Home's page: of the sign-in pages' origin and in the same tab, so the tab's own storage there is the one the sign-in page reads. */
const supervisorUnderHome = async (tab) => {
    check(atHome(tab), `the tab is at ${tab.url()}: the supervisor's frame under Home's page cannot be read there`);
    let frame;
    for (const end = Date.now() + 10000; !(frame = tab.frames().find((fr) => fr.url().startsWith(`${S}://supervisor.${root}/`))) && Date.now() < end; ) await tab.waitForTimeout(100);
    check(frame, `no frame of the supervisor's is under Home's page at ${tab.url()}`);
    return frame;
};
/**
 * WHAT THE SIGN-IN PAGE KEEPS IN THE TAB OF ITS ROUNDS INTO `name` (Supervisor ui src/sign-in/arrival-does.ts
 * `notesFor`), each a time, 0 where there is none. `posted`, THE MARK: when it last sent the tab into the app. `let`:
 * when it last let through an arrival that said a cause of its own inside the eight seconds after the mark
 * (gofractally/psibase#3394; the pages before that issue keep no such note). `retried`: when it last tried once more
 * by itself for an arrival inside them that said none (the pages before that issue: for every arrival inside them).
 * Read where the page keeps them, the tab's own storage under the sign-in pages: through the supervisor's frame
 * under Home's page, or in the tab itself where it stands at the sign-in pages. Nothing where it is at neither.
 * THE WALK'S INSTRUMENT, AND NOTHING IT HOLDS: by these a step SAYS which case of the page's rule a take walked.
 */
const signInNotes = async (tab, name) => {
    const where = atHome(tab) ? await supervisorUnderHome(tab) : new URL(tab.url()).host === `supervisor.${root}` ? tab.mainFrame() : undefined;
    if (!where) return undefined;
    const [posted, let_, retried] = await where.evaluate(
        (keys) => keys.map((key) => Number(window.sessionStorage.getItem(key) ?? 0)),
        ["returned", "let-through", "retried"].map((kind) => `psibase.sign-in.${kind}.${name}`),
    );
    return { posted, let: let_, retried };
};
/**
 * THE INSTRUMENT: WHETHER THE ROUND THAT BEGAN AT `began` CAME TO THE SIGN-IN PAGE INSIDE THE EIGHT SECONDS after the
 * page last sent the tab into `name`, by the page's own notes (`signInNotes`; `before`: as they stood before the
 * round). `inside` true: the page wrote one of its two notes of an arrival inside them in this round, the
 * let-through's or the try's, and which is said. `inside` false: it wrote neither, and the tab is back in the app:
 * the round was an ordinary one, later than those seconds. Undefined: it cannot be said (the notes could not be read;
 * or the tab stands at a screen of the sign-in page's own, which leaves no note).
 */
const roundCame = async (tab, name, before, began) => {
    const after = await signInNotes(tab, name).catch(() => undefined);
    if (!before || !after) return { inside: undefined, said: `WHETHER THE ROUND CAME INSIDE THE EIGHT SECONDS after the tab was last sent into Home CANNOT BE SAID: the sign-in page's notes could not be read ${before ? "after" : "before"} the round (the tab is at ${tab.url().slice(0, 100)})` };
    const went = before.posted ? `the copy went ${began - before.posted} ms after the sign-in page last sent the tab into Home` : "the sign-in page kept no time of sending the tab into Home when the copy went";
    const since = (at) => (before.posted ? `, ${at - before.posted} ms after its note of sending the tab into Home` : "");
    if (after.let >= began) return { inside: true, said: `${went}; THE ROUND CAME INSIDE THE EIGHT SECONDS: the sign-in page noted it as one it let through${since(after.let)}` };
    if (after.retried >= began) return { inside: true, said: `${went}; THE ROUND CAME INSIDE THE EIGHT SECONDS: the sign-in page noted it as its one try by itself for an app that sent the tab back${since(after.retried)}` };
    if (!atHome(tab)) return { inside: undefined, said: `${went}; WHETHER THE ROUND CAME INSIDE THE EIGHT SECONDS CANNOT BE SAID: the tab stands at ${tab.url().slice(0, 100)}, and a screen of the sign-in page's own leaves no note` };
    return { inside: false, said: `${went}; THE ROUND CAME OUTSIDE THE EIGHT SECONDS: the sign-in page wrote no note of an arrival inside them` };
};
/**
 * A TAB THAT COMES TO THE SIGN-IN PAGE WITHIN EIGHT SECONDS OF BEING SENT INTO AN APP may be taken to have been sent
 * back by that app (Supervisor ui src/sign-in/arrival-does.ts), which an address a person types is not, and a key
 * lost later than that is not either. When the tab was last sent into `name` is read where the sign-in page keeps it
 * (the tab's own storage under the sign-in pages, through the supervisor's frame under Home's page), and the step
 * waits until those eight seconds are over, and no longer. Gives how long it waited, in ms.
 * THE EIGHT SECONDS ARE THE PAGE'S: `POSTED_MS` (8000) in Supervisor ui src/sign-in/arrival-does.ts (on the pages
 * before gofractally/psibase#3394, `BOUNCE_WINDOW_MS` in src/sign-in/main.ts). The 8500 here is that and half a
 * second, a number of the walk's own: where the page's changes, this one follows it.
 */
const pastTheReturn = async (tab, name) => {
    const frame = await supervisorUnderHome(tab);
    const sent = Number((await frame.evaluate((key) => window.sessionStorage.getItem(key), `psibase.sign-in.returned.${name}`)) ?? 0);
    const left = Math.max(0, 8500 - (Date.now() - sent));
    if (left) await tab.waitForTimeout(left);
    return left;
};
/** `pastTheReturn` after a sign-up that ended in Home, in a step's words. */
const waitedOut = (waited) => (waited ? `the change was made ${waited} ms later than it could have been: eight seconds from when the sign-up sent the tab into Home` : "the eight seconds from when the sign-up sent the tab into Home were over before the change was made");

const e = await visitor("E");
/** The wallet's page in Home, in the tab of E: where step 1 left it. */
let eAt;
await step(e, `HOME'S OWN PAIR, 1: ${E} signs up and creates a token in the wallet in Home. THEN THE COPY UNDER HOME'S PAGES GOES WHILE HOME'S PAGE STANDS AT THE WALLET (deleted from a tab at the vault's own address, as when the browser clears that storage; Home's address is not loaded again), and "Create token" is pressed. WHAT COMES IS TOLD HERE AS IT IS FOUND, and is held against the rule in the step after the pair`, async () => {
    await signedUpInHome(e, E);
    eAt = await signsInHome(e, E);
    // THE SIGN-UP SENT THE TAB INTO HOME MOMENTS AGO, and whether this step's round comes to the sign-in page inside
    // eight seconds of that is the machine's speed. Inside them the page's rule has cases of its own
    // (gofractally/psibase#3394: such a round is let through, ONCE in 32 seconds; on the pages before that issue it
    // was the page's one try for an app that sent the tab back): this round would use up what the next step's round
    // is there to be given. So the step waits out what is left of those seconds (`pastTheReturn`) and says how long:
    // this round is the ordinary one in every take, a key lost later than that, and leaves the page no note.
    const waited = await pastTheReturn(e.page, "home");
    return `${waitedOut(waited)}. ${await copyGoes(e, E, eAt, "1 (the copy deleted under the standing page)")}`;
});

await step(e, `HOME'S OWN PAIR, 1 AGAIN IN THE SAME TAB, AFTER THE ROUND THAT WENT WELL, AND AT ONCE: the copy under Home's pages goes once more while Home's page stands at the wallet, and "Create token" is pressed with no look first, so that the tab is at the sign-in page again INSIDE THE EIGHT SECONDS after that page sent it into Home (gofractally/psibase#3394): THE NEXT KEY LOST IS ASKED FOR BY ITSELF AGAIN, AND NO LOGIN IS SIGNED ON THE WAY (Home's session is not ended for a login made anew, in a round nobody pressed for). Whether the round came inside those seconds is said by the sign-in page's own notes; where it did not, the step says NOT REACHED. WHAT COMES IS TOLD HERE AS IT IS FOUND, and is held against the rule in the step after the pair`, async () => {
    const which = "1 again (the copy deleted once more, in the same tab, at once after the round that went well)";
    if (notedUnder("1 ")) return notBegun(which, "step 1 was not as the rule says, so no round went well in this tab");
    const tab = e.page;
    if (!atHome(tab)) return notBegun(which, `the tab of the step above is not in Home: it is at ${tab.url().slice(0, 120)}`);
    // THE FIRST ROUND SENT THE TAB INTO HOME MOMENTS AGO, and this step's round is to come to the sign-in page inside
    // eight seconds of that: nothing is waited for, and "Create token" is pressed at once (`copyGoes`, `inside`).
    // A KEY ROUND THERE IS NOT THE APP SENDING THE TAB BACK: the page lets it through, once in 32 seconds, and ends
    // nothing. (The NEXT such round inside those 32 seconds ends at the page's own no-key screen, with its one press:
    // not walked, and said in the walk's last lines.)
    return copyGoes(e, E, eAt, which, { inside: true });
});

// `relogin=<name>` IS THE SIGN-IN PAGE'S OWN SENDING (Supervisor ui sign-in/switch-sent.ts `reloginParams`): the
// arrival is the page's own only where the address carries the value the page kept in the tab when it sent itself
// there, and that note is taken out as it is read (gofractally/psibase#3359: before, any address that named the same
// app and account within half a minute of the page's own was taken for it). Here no round of the page's own was made
// for the account at all: the address is anybody's, and the visit goes on as any other. (manage-keys.mjs types it
// straight after the page's own, where storage is shared.)
await step(e, `A \`relogin=<name>\` ADDRESS TYPED BY HAND ASKS FOR NOTHING, with frames apart: the sign-in page's address for Home that names ${E} and says "replaced" is typed into the tab of the steps above. No passkey is asked for, nothing is said of keys replaced or changed on another device, the vault's own page asks nothing, and the tab ends in Home at the place the address names, still ${E}'s. WHAT COMES IS TOLD HERE AS IT IS FOUND, and is held against the rule in the step after the pair`, async () => {
    const which = "relogin by hand";
    const tab = e.page;
    if (!atHome(tab)) return notBegun(which, `the tab of the steps above is not in Home: it is at ${tab.url().slice(0, 120)}`);
    const waited = await pastTheReturn(tab, "home");
    e.log.length = 0;
    e.visited.length = 0;
    e.grants.length = 0;
    // (What the page says is looked at while the tab is on its way: a sentence shown for a moment is still one.)
    let told = "";
    let busy = false;
    const watch = setInterval(() => {
        if (busy) return;
        busy = true;
        void tab
            .locator("body")
            .innerText({ timeout: 500 })
            .then((t) => (/(replaced|changed) on another device/.test(t) ? (told = t.replace(/\s+/g, " ")) : undefined))
            .catch(() => undefined)
            .finally(() => (busy = false));
    }, 150);
    // (The vault's own page is looked at, and nothing is pressed there.)
    const looks = atGrantPage(e, null);
    let ended = false;
    try {
        await tab.goto(`${SIGN_IN}?${new URLSearchParams({ app: "home", path: ISSUE_PLACE, relogin: E, why: "replaced" })}`).catch(() => undefined);
        for (const end = Date.now() + 60000; Date.now() < end && !e.grants.some((g) => g.kind === "asked"); ) {
            const at = new URL(tab.url());
            if (atHome(tab) && `${at.pathname}${at.search}` === ISSUE_PLACE) {
                ended = true;
                break;
            }
            await tab.waitForTimeout(150);
        }
    } finally {
        looks();
        clearInterval(watch);
    }
    const said = `typed${waited ? ` (after ${waited} ms more: eight seconds from when the tab was last sent into Home)` : ""}: by way of ${route(e)}; the tab is at ${tab.url().slice(0, 120)}; the vault's page on the way: ${e.grants.map((g) => `${g.kind} "${g.title}"`).join(", ") || "not seen"}; the passkey: ${JSON.stringify(prompts(e))}; of keys replaced or changed on another device: ${told ? `"${told.replace(/^.*?(.{0,60}(replaced|changed) on another device.{0,80}).*$/, "$1")}"` : "nothing said"}`;
    let not;
    try {
        check(ended, `the tab did not end in Home at ${ISSUE_PLACE}`);
        check(!told, "the sign-in page said that keys were replaced or changed on another device");
        check(prompts(e).get === 0 && prompts(e).create === 0, "the passkey was asked for");
        check(!e.grants.some((g) => g.kind === "asked"), "the vault's own page asked");
        check((await sessionSub(e, "home")) === E, `Home's session is ${await sessionSub(e, "home")}'s`);
    } catch (err) {
        not = String(err?.message ?? err).split("\n")[0];
    }
    if (not) notAsRuled.push(`${which}: ${not}`);
    return `${said}. ${not ? `NOT AS THE RULE SAYS: ${not}` : "AS THE RULE SAYS"}`;
});

const f = await visitor("F");
/** The wallet's page in Home, in the tab of F: where step 2 left it. */
let fAt;
await step(f, `HOME'S OWN PAIR, 2: ${F} signs up and creates a token in the wallet in Home. THEN THE VAULT IS LOCKED BY ITS HOLDER, on the vault's own page IN ANOTHER TAB, WHILE HOME'S PAGE STANDS AT THE WALLET (Home's address is not loaded again): the copy under Home's pages no longer stands, and "Create token" is pressed. WHAT COMES IS TOLD HERE AS IT IS FOUND, and is held against the rule in the step after the pair`, async () => {
    await signedUpInHome(f, F);
    fAt = await signsInHome(f, F);
    const { page, inHome, n } = fAt;
    // (As in step 1, and for the same cause: a round inside eight seconds of the sign-up's sending would be the ONE
    // the sign-in page lets through in 32 seconds, and the next step's round, where it too came inside eight seconds
    // of a sending, would end at that page's own no-key screen, with the person never at the vault's question.)
    const waited = await pastTheReturn(f.page, "home");
    const epochBefore = await epochOf(f, F);
    f.log.length = 0;
    f.visited.length = 0;
    f.grants.length = 0;
    f.requests.length = 0;
    const stop = atGrantPage(f);
    let found;
    let epochNow;
    try {
        const other = await f.context.newPage();
        try {
            await other.goto(`${VAULT}/?account=${F}`);
            await other.waitForSelector("#lock:not([hidden])", { timeout: T });
            await other.click("#lock");
            await other.waitForFunction(() => document.getElementById("state-text")?.textContent === "Locked", null, { timeout: T });
        } finally {
            await other.close();
        }
        const changed = Date.now();
        epochNow = await epochOf(f, F);
        check(epochNow > epochBefore && epochNow % 2 === 1 && epochNow - epochBefore <= 2, `the account's epoch went from ${epochBefore} to ${epochNow}`);
        found = await afterTheChange(f, page, inHome, n, changed);
    } finally {
        stop();
    }
    const { came, pressed } = found;
    const said = `${waitedOut(waited)}; epoch ${epochBefore} -> ${epochNow}. ${await foundSaid(f, page, n, found)}`;
    let not;
    try {
        check(pressed, "Home's page moved by itself before anything was pressed");
        check(came.kind === "taken", "the tab was not taken by itself");
        check(came.docks, "the tab was taken by another address than the dock's own round");
        check(came.back, "the tab did not come back to the same place in Home");
        // THE PASSKEY, ONCE: it unlocks the vault, and nothing else on the way asks for it.
        check(prompts(f).get === 1 && prompts(f).create === 0, `the passkey was asked for ${prompts(f).get} time(s), and made ${prompts(f).create} time(s)`);
        // THE QUESTION, ONCE: the vault was locked, so its own copy needed the passkey in this visit and its record of
        // the grant is behind the epoch: its own page asks before it gives Home's pages their keys again (Vault ui
        // enter/again.ts, 1 and 2). The dock's round, which gives again with no question where the grant stands
        // (step 1), does not take that question away.
        const questions = f.grants.filter((g) => g.kind === "asked");
        check(questions.length === 1 && questions[0].title.includes(`home.${rootName}`) && questions[0].title.includes(F), `the vault's own page asked ${questions.length} time(s) on the way (${questions.map((g) => `"${g.title}"`).join(", ") || "nothing"}): after a lock it asks once, for Home and this account`);
        // WHAT IS UNDER HOME'S PAGES AFTER THE ROUND STANDS: it is of the epoch the lock moved the account to.
        const placed = grantsIn(await vaultKeeps(f), HOME);
        check(placed.length === 1 && placed[0].app === "home" && placed[0].epoch === epochNow, `the copy under Home's pages after the round does not stand (the epoch is ${epochNow})`);
        check((await keyMarks(f.page)).includes(F), "Home's tab does not keep the account as taken after the round");
        await doneAgainInHome(f, page, F, n);
    } catch (err) {
        not = String(err?.message ?? err).split("\n")[0];
    }
    if (not) notAsRuled.push(`2 (the vault locked under the standing page): ${not}`);
    return `${said}. ${not ? `NOT AS THE RULE SAYS: ${not}` : "AS THE RULE SAYS; and done again in Home: the token is created, the passkey not asked for again, and Home let its mark go"}`;
});

/** The vault's own page on the way into an app, as a step saw it: each time, whether it asked or only showed, and its title. */
const grantsSaid = (p) => p.grants.map((g) => `${g.kind} "${g.title}"`).join(", ") || "not seen";
/** `name`'s vault is locked by its holder: on the vault's own page, in another tab of the same browser, by its "Lock" (as step 2 does). */
const lockedByHolder = async (p, name) => {
    const other = await p.context.newPage();
    try {
        await other.goto(`${VAULT}/?account=${name}`);
        await other.waitForSelector("#lock:not([hidden])", { timeout: T });
        await other.click("#lock");
        await other.waitForFunction(() => document.getElementById("state-text")?.textContent === "Locked", null, { timeout: T });
    } finally {
        await other.close();
    }
};
/** What the vault's own page says of `name`'s vault ("Locked", "Unlocked"), read in another tab of the same browser. */
const vaultSays = async (p, name) => {
    const other = await p.context.newPage();
    try {
        await other.goto(`${VAULT}/?account=${name}`);
        await other.waitForFunction(() => (document.getElementById("state-text")?.textContent ?? "").trim() !== "", null, { timeout: T });
        return ((await other.locator("#state-text").textContent()) ?? "").trim();
    } finally {
        await other.close();
    }
};
/**
 * THE SUPERVISOR FRAME'S NOTES OF A CALL IT COULD NOT SIGN (Supervisor ui vault-locked.ts: of a locked vault, of a key
 * that is not there), MADE OLDER BY THE WALK, AS A PERSON'S MINUTE AWAY WOULD: from a tab at the supervisor's own
 * address that runs no script (`/common/chainid`), the time (`at`) in each of the two notes that is there is lowered
 * by 61 000 ms; the account in it stays, and nothing else is written. No minute is waited. Gives each note that was
 * there (`made`: its account, and its age in ms before and after) and that in words.
 */
const frameNotesOlder = async (p) => {
    const tab = await p.context.newPage();
    try {
        await tab.goto(`${S}://supervisor.${root}/common/chainid`);
        const made = await tab.evaluate(
            (keys) => {
                const out = [];
                for (const key of keys) {
                    let note = null;
                    try {
                        note = JSON.parse(window.localStorage.getItem(key) ?? "null");
                    } catch {
                        // (Not a note: left as it is.)
                    }
                    if (!note || typeof note.account !== "string" || typeof note.at !== "number") continue;
                    const before = Date.now() - note.at;
                    window.localStorage.setItem(key, JSON.stringify({ ...note, at: note.at - 61000 }));
                    out.push({ key, account: note.account, before, after: Date.now() - JSON.parse(window.localStorage.getItem(key)).at });
                }
                return out;
            },
            ["psibase.vault-locked.v1", "psibase.key-missing.v1"],
        );
        return { made, said: made.map((m) => `"${m.key}" for ${spelled(m.account)}, ${m.before} ms old, made ${m.after} ms old`).join("; ") || "none was there" };
    } finally {
        await tab.close();
    }
};
/**
 * WHERE A ROUND FIRST WAITS FOR THE PERSON, with nothing pressed for them (the step has `atGrantPage` looking only),
 * looked for 60 s from the press. `question`: the vault's own page asks "Let … use …?" (`title`). `unlocked`: the
 * vault's own page says that the vault is unlocked, with its way back. `end`: the sign-in page's end screen, with its
 * way back. `says`: the sign-in page's own screen, with its one press. `home`: the tab is in Home (Home's note is up,
 * or it came back by itself, or it never left in 20 s). `nothing`: none of these. `said`: which, in words.
 */
const standsWaiting = async (p) => {
    const tab = p.page;
    let away = false;
    for (const pressed = Date.now(); ; ) {
        const at = new URL(tab.url());
        const question = p.grants.find((g) => g.kind === "asked");
        if (question && at.host === `vault.${root}`) return { kind: "question", title: question.title, said: `the tab stands at the vault's own page, which asks "${question.title}"` };
        if (at.host === `vault.${root}` && at.pathname === "/passkey.html" && (await tab.locator(`button:has-text("Back to home.${rootName}")`).first().isVisible().catch(() => false)))
            return { kind: "unlocked", said: `the tab stands at the vault's own page, which says "${((await tab.locator("main").innerText().catch(() => "")) ?? "").replace(/\s+/g, " ").trim().slice(0, 200)}"` };
        if (at.host === `supervisor.${root}` && (await visible(tab, "#view-done:not([hidden]) #done-go:not([hidden])")))
            return { kind: "end", said: `the tab stands at the sign-in page's end screen: "${((await tab.locator("#done-detail").innerText().catch(() => "")) ?? "").trim()}"` };
        if (at.host === `supervisor.${root}` && (await visible(tab, "#view-refused:not([hidden]) #btn-refused-retry")))
            return { kind: "says", said: `the tab stands at the sign-in page's own screen: "${((await tab.locator("#refused-title").innerText().catch(() => "")) ?? "").trim()}" [${((await tab.locator("#btn-refused-retry").innerText().catch(() => "")) ?? "").trim()}]` };
        if (atHome(tab)) {
            const note = await homeNote(tab);
            if (note) return { kind: "home", said: `the tab is in Home with Home's note up: "${note.said}"` };
            if (away) return { kind: "home", said: "the tab left Home and is back in it, with nothing asked of the person" };
            if (Date.now() - pressed > 20000) return { kind: "home", said: "20 s after the press the tab is still in Home, with no note" };
        } else away = true;
        if (Date.now() - pressed > 60000) return { kind: "nothing", said: `60 s later the tab is at ${tab.url().slice(0, 160)}: "${((await tab.locator("body").innerText().catch(() => "")) ?? "").replace(/\s+/g, " ").slice(0, 200)}"` };
        await tab.waitForTimeout(150);
    }
};
/**
 * HOME'S ADDRESS OF THE WALLET'S "Issue" PAGE IS TYPED where Home's pages hold no key that stands, and the step waits
 * until that page stands with nothing more on its way. A load of Home's address can have the dock take the tab
 * through the sign-in page quietly, once (gofractally/psibase#3208: where the supervisor's frame under Home's page
 * does not say the dock's account; where that round would take a question the tab is sent straight back).
 * WHETHER IT WILL IS THE DOCK'S TO SAY, AND THE DOCK SAYS IT: `window.__home.device` is who the supervisor's frame
 * said this device is entered as (nothing until the frame has said; the dock itself waits 20 s for that word, Home
 * ui carry.ts `ASK_WAIT_MS`, and discards the app's frame where the word is another's or nobody's), and once it is
 * the dock's own account (`window.__home.account`) the dock makes no such round for this load (Home ui main.ts
 * `onDevice`: the two agree). So the page is taken to stand once the form is up AND the dock has that word. No time
 * is waited out: a machine however slow cannot outrun it. Gives the wallet's page, where it is, and by which pages
 * the tab went (a quiet round that was made is among them: an address of the sign-in page that says `quiet=1`).
 */
const typedBackInHome = async (p) => {
    const inHome = appIn(p.page, wallet, root);
    const page = inHome.asPage();
    p.visited.length = 0;
    await page.goto(`${HOME}${ISSUE_PLACE}`).catch(() => undefined);
    for (const typed = Date.now(); ; ) {
        const at = new URL(p.page.url());
        const here = atHome(p.page) && `${at.pathname}${at.search}` === ISSUE_PLACE && (await page.locator("#create-precision").isVisible().catch(() => false));
        const dock = here ? await p.page.evaluate(() => ({ account: window.__home?.account ?? null, device: window.__home?.device ?? null })).catch(() => undefined) : undefined;
        if (dock && typeof dock.account === "string" && dock.device === dock.account) return { page, inHome, way: route(p) };
        if (Date.now() - typed > 60000) throw new Error(`60 s after Home's address was typed the wallet's "Issue" page does not stand in Home with the dock's word that this device is its account's: the tab is at ${p.page.url().slice(0, 160)}, having gone by ${route(p)}${dock ? `; the dock is ${JSON.stringify(dock.account)}'s and says this device is ${JSON.stringify(dock.device)}'s` : ""}`);
        await p.page.waitForTimeout(200);
    }
};

await step(f, `HOME'S OWN PAIR, 2 AGAIN IN THE SAME TAB, AFTER THE ROUND THAT WENT WELL, AND THIS TIME THE PERSON LEAVES. (A) ${F}'s vault is locked once more, in another tab, while Home's page stands at the wallet, and "Create token" is pressed: the tab is taken BY ITSELF again, and the person LEAVES at the first thing the round asks of them: nothing is pressed there, and Home's address of the same place is typed. (B) "Create token" again: NOBODY IS TAKEN ANYWHERE a second time; Home's note is over the wallet, with ONE press. (C) THAT PRESS, MORE THAN A MINUTE AFTER THE CALL THAT FAILED, AS THE WALK MAKES IT (no minute is waited: the time in each note the supervisor's frame left in its origin's storage when the call was refused is lowered by 61 000 ms, from a tab at the supervisor's own address that runs no script; the account in it stays, and nothing else is written): the round is made for ${F}, the account Home is entered as, and gone through with; the keys under Home's pages stand; done again, the token is created. WHAT COMES IS TOLD HERE AS IT IS FOUND, and is held against the rule in the step after the pair`, async () => {
    const which = "2 again (the vault locked once more, in the same tab; the round left; the note's press, late)";
    if (notedUnder("2 ")) return notBegun(which, "step 2 was not as the rule says, so no round went well in this tab");
    const told = [];
    let not;
    try {
        const n = (await tokens(fAt.page)).length;
        const epochBefore = await epochOf(f, F);
        // A. LOCKED AGAIN, PRESSED, AND LEFT.
        f.log.length = 0;
        f.visited.length = 0;
        f.grants.length = 0;
        const looks = atGrantPage(f, null);
        let stood;
        try {
            await lockedByHolder(f, F);
            await createToken(fAt.page);
            stood = await standsWaiting(f);
        } finally {
            looks();
        }
        const epochNow = await epochOf(f, F);
        const round = firstAsked(f);
        told.push(`A. locked again (epoch ${epochBefore} -> ${epochNow}) and "Create token" pressed: ${round.asked ? `the sign-in page was asked ${JSON.stringify(round.asked)}` : "the tab was never at the sign-in page"}; by way of ${route(f) || "no address"} ${stood.said}; the passkey: ${JSON.stringify(prompts(f))}`);
        check(round.docks, "A: after the round that went well the tab was not taken by itself by the dock's own round");
        check(stood.kind === "question" && stood.title.includes(`home.${rootName}`) && stood.title.includes(F), "A: the round does not stand at the vault's question for Home and this account");
        const back = await typedBackInHome(f);
        const marks = await keyMarks(f.page);
        const says = await vaultSays(f, F);
        const kept = grantsIn(await vaultKeeps(f), HOME);
        told.push(`LEFT there, nothing pressed, and Home's address typed (by way of ${back.way || "Home alone"}): the vault's own page says "${says}"; under Home's pages: ${named(kept)}; Home's tab keeps ${JSON.stringify(marks)} as taken`);
        check(says === "Locked", "A: the round was left and the vault is not locked");
        check(!kept.some((g) => g.epoch === epochNow), "A: the round was left and a copy that stands is under Home's pages");
        check(marks.includes(F), "A: Home's tab does not keep the account as taken after the round that was left");
        // B. AGAIN: NOBODY IS TAKEN ANYWHERE.
        f.log.length = 0;
        f.visited.length = 0;
        f.grants.length = 0;
        await createToken(back.page);
        const again = await whatComes(f, back.page, back.inHome, n);
        told.push(`B. "Create token" again: ${comesSaid(again)}; the passkey: ${JSON.stringify(prompts(f))}`);
        check(again.kind === "note", "B: Home's note did not come up over the wallet");
        check(again.note.presses.length === 1 && again.note.presses[0].says === "Use your passkey" && again.note.presses[0].does === "key-round", "B: Home's note has not its ONE press");
        const named1 = /^This device has no key for (.+)\.$/.exec(again.note.said);
        check(again.note.said === "Your vault is locked on this device." || (named1 && spelled(named1[1]) === F), "B: Home's note says neither that the vault is locked nor that this device has no key for the account");
        check(prompts(f).get === 0 && prompts(f).create === 0, "B: the passkey was asked for");
        // C. THE PRESS, LATE.
        const older = await frameNotesOlder(f);
        told.push(`C. BEFORE THE PRESS the supervisor frame's notes: ${older.said}`);
        check(older.made.length >= 1 && older.made.every((m) => m.after > 60000), "C: the supervisor's frame left no note of the call that was refused, to be made older");
        check(await homeNote(f.page), "C: Home's note did not stay up while the frame's notes were made older");
        f.log.length = 0;
        f.visited.length = 0;
        f.grants.length = 0;
        const stop = atGrantPage(f);
        let came;
        try {
            await f.page.click('#note button[data-do="key-round"]');
            for (const pressed = Date.now(); atHome(f.page) && Date.now() - pressed < 20000; ) await f.page.waitForTimeout(150);
            came = atHome(f.page) ? { kind: "nothing", says: "20 s after the note's press the tab is still in Home" } : await whatComes(f, back.page, back.inHome, n, { left: true });
        } finally {
            stop();
        }
        const placed = grantsIn(await vaultKeeps(f), HOME);
        told.push(`THE PRESS: ${comesSaid(came)}; the vault's page on the way: ${grantsSaid(f)}; the passkey: ${JSON.stringify(prompts(f))}; under Home's pages now: ${named(placed)}`);
        check(came.kind === "taken" && came.docks, "C: the note's press, late, did not make the dock's own round");
        check(came.back, "C: the tab did not come back to the same place in Home");
        // FOR THE ACCOUNT THE DOCK IS ENTERED AS, all the way: every page of the vault's the tab went by.
        const hops = f.visited.map((u) => new URL(u)).filter((u) => u.host === `vault.${root}` && u.searchParams.has("account"));
        check(f.grants.length >= 1 && f.grants.every((g) => g.title.includes(`home.${rootName}`) && g.title.includes(F)) && hops.every((u) => spelled(u.searchParams.get("account")) === F), "C: the round was not for Home and this account all the way");
        check(f.grants.filter((g) => g.kind === "asked").length === 1, "C: the vault's own page did not ask once, after a lock");
        check(prompts(f).get === 1 && prompts(f).create === 0, "C: the passkey was not used once");
        check(placed.length === 1 && placed[0].app === "home" && placed[0].epoch === epochNow, `C: the copy under Home's pages after the round does not stand (the epoch is ${epochNow})`);
        await doneAgainInHome(f, back.page, F, n);
    } catch (err) {
        not = String(err?.message ?? err).split("\n")[0];
    }
    if (not) notAsRuled.push(`${which}: ${not}`);
    return `${told.join(". ")}. ${not ? `NOT AS THE RULE SAYS: ${not}` : "AS THE RULE SAYS; and done again in Home: the token is created, the passkey not asked for again, and Home let its mark go"}`;
});

/** Cases of the rule that this run did not reach, each with the unit test that holds it: said in the walk's last lines. */
const notReached = [
    `the dock's round with the frame's request FOR AN APP NEVER GIVEN THE ACCOUNT: a person has no way to it (every way into Home passes the vault's own page, which records the grant). Held by Supervisor ui src/sign-in/dock-round-note.test.ts, "STILL THE QUESTION: AN APP NEVER GIVEN THE ACCOUNT (the vault has no record of such a grant). The note is not even asked for"`,
    // (The second key round inside the eight seconds: said here only where step "1 AGAIN" did not hold it in this take.)
    ...(secondRound.held
        ? []
        : [
              `the second key round for one key within eight seconds of the sign-in page's last send-on, let through with nothing ended (gofractally/psibase#3394): ${secondRound.why}. Held by Supervisor ui src/sign-in/arrival-does.test.ts, "A KEY ROUND INSIDE THE EIGHT SECONDS goes on as what it says, once in 32 seconds": "it is let through whatever the vault's frame keeps: nothing is ended, and it is not noted as the page's one try"`,
          ]),
    `the NEXT key round inside the eight seconds of a send-on, under 32 seconds after one the sign-in page let through, which ends at that page's own no-key screen with its one press: this walk loses a key twice in one tab, and not a third time. Held by Supervisor ui src/sign-in/arrival-does.test.ts, "A KEY ROUND INSIDE THE EIGHT SECONDS goes on as what it says, once in 32 seconds": "THE BOUND: the next one inside the eight seconds of a post, under 32 seconds after it, ends at the page's own no-key screen"`,
];

// AFTER A SIGN-OUT (Vault ui frame.ts: signing out of the dock as an account raises the account's epoch, and the
// vault's kept key goes; enter/again.ts "WHAT ENDS IT"). The sign-out is made in Home's own menu IN A SECOND TAB,
// while Home's page stands at the wallet in the first. WHICH ROAD THE FIRST TAB THEN TAKES IS TOLD AS FOUND: the
// dock's own round with the frame's request, or an ordinary sign-in (Home's "Sign in", the sign-in page's "Log in as
// …" or its first screen). The walk presses in turn what each page offers a person on the way to the transaction and
// answers the vault's question with yes. THE PASSKEY IS NOT ANSWERED: the walk's device is told not to answer by
// itself (as before a person who looks at the question and does nothing), so the question stands.
// HELD IN EVERY OUTCOME: the person is left at a passkey question, and nothing was signed and sent before it (no
// transaction left the browser from the sign-out on). WHERE THE DOCK'S ROUND WITH THE REQUEST CAME and the vault's
// own page was reached, it ASKED, once, for Home and this account: the still-asked case, walked. Where it did not
// come, the walk's last lines say so and name the unit test that holds the case.
// FIRST, WITH NOTHING PRESSED, ONE LINE IS HELD (it was open for gofractally/psibase#3407, which is mended): the first
// tab learns of the sign-out made in the other, and somebody at a place that needs an account is taken to the sign-in
// page, with nobody's press. Inside the dock the wallet's own page, come up for nobody, asks the dock for the sign-in
// round (Tokens ui src/components/sign-in-card.tsx), and the dock makes it, once for a place (Home ui arrive.ts
// `visitorRound`). The tab is given TAKEN_MS for the round (it comes as the page learns who is there: no press is
// waited for), and the line says where the tab stands.
// THEN THE STEP'S OWN SUBJECT IS WALKED FROM WHERE THE TAB WAS TAKEN: what each page offers a person on the way to the
// transaction is pressed in turn. Home's bar's call for nobody ("Sign in": the bar's own control, by its
// words) is among what is pressed wherever the tab is in Home as nobody; behind the held line that is only where the
// tab came back there, and the step's line names it where it was pressed.
/** How long the first tab is given to be taken to the sign-in page by itself after the sign-out in the other tab. */
const TAKEN_MS = 10000;
/** The words of Home's bar where nobody is signed in (Home ui arrive.ts `SIGN_CALL`). */
const BAR_CALL = "Sign in";
await step(e, `AFTER A SIGN-OUT, WITH HOME STILL UP IN THE FIRST TAB: ${E} signs out in Home's own menu in a second tab while Home's page stands at the wallet in the first; then, in the first, what a person can press toward the transaction is pressed in turn, and the passkey is left unanswered. IN EVERY OUTCOME THE PERSON IS LEFT AT A PASSKEY QUESTION AND NO TRANSACTION LEFT THE BROWSER BEFORE IT; which road came is told as found; where it was the dock's own round with the frame's request, the vault's own page asked. Held against the rule in the step after the pair`, async () => {
    const which = "after a sign-out";
    const tab = e.page;
    if (!eAt || !atHome(tab)) return notBegun(which, `the tab of the steps above is not in Home: it is at ${tab.url().slice(0, 120)}`);
    const told = [];
    let not;
    try {
        const epochBefore = await epochOf(e, E);
        e.log.length = 0;
        e.visited.length = 0;
        e.grants.length = 0;
        e.requests.length = 0;
        const other = await e.context.newPage();
        try {
            await other.goto(`${HOME}/`);
            await other.click("#me", { timeout: T });
            await other.waitForSelector("#panel-me.open", { timeout: T });
            await other.locator('#panel-me.open [data-do="sign-out"]:visible').first().click({ timeout: T });
            for (const end = Date.now() + 60000; ; ) {
                if (new URL(other.url()).host === `home.${root}` && (await other.evaluate(() => window.__home && window.__home.account === null).catch(() => false))) break;
                if (Date.now() > end) throw new Error(`signing out in the second tab did not end in Home as nobody: that tab is at ${other.url().slice(0, 120)}`);
                if (await other.locator("#leave-go").isVisible().catch(() => false)) await other.click("#leave-go").catch(() => {});
                await other.waitForTimeout(300);
            }
        } finally {
            await other.close();
        }
        const epochNow = await epochOf(e, E);
        const session = await sessionSub(e, "home");
        told.push(`signed out in Home's menu in a second tab: the account's epoch ${epochBefore} -> ${epochNow}; Home's session is ${session ? `${session}'s` : "nobody's"}`);
        // FROM HERE ON: what leaves the browser is counted, and the device answers no passkey question by itself.
        const from = e.requests.length;
        await passkeysAnswer(e, false);
        // HELD (gofractally/psibase#3407, mended): with nothing pressed, the first tab is at the sign-in page within
        // TAKEN_MS of the sign-out made in the other tab (by the walk's own record of this tab's addresses).
        for (const since = Date.now(); Date.now() - since < TAKEN_MS && !firstAsked(e).asked; ) await tab.waitForTimeout(200);
        const taken = !!firstAsked(e).asked;
        const stands = new URL(tab.url());
        // (Where the tab stands, in words: Home's own place, or another host's first name and its path. Never what an address asks.)
        const standsAt = stands.host === `home.${root}` ? stands.pathname : `${stands.host.split(".")[0]}${stands.pathname}`;
        told.push(`in the ${TAKEN_MS} ms after it, with nothing pressed in the first tab: ${taken ? "the tab was taken to the sign-in page" : `the tab was taken nowhere, and stands at ${standsAt}`}`);
        // (Wrong expectation: the tab left where it stood, at the wallet's place in Home, under a bar that offers only
        // its call to sign in and over a page of the wallet's that says where to sign in and asks the dock for nothing: what
        // a person saw before gofractally/psibase#3407 was mended.)
        hold(`after a sign-out made in another tab, whether the tab at the wallet's place in Home was taken to the sign-in page with nobody's press within ${TAKEN_MS} ms (it stands at ${standsAt})`, taken, true, false);
        const did = [];
        let asked = false;
        let typed = false;
        let created = false;
        let pressedAt;
        const stop = atGrantPage(e);
        try {
            for (const began = Date.now(); Date.now() - began < 90000; await tab.waitForTimeout(200)) {
                if (prompts(e).get + prompts(e).create > 0) {
                    asked = true;
                    break;
                }
                // (What Home's page does BY ITSELF is given 3 s first; and a press is given 5 s to take the tab on.)
                if (Date.now() - began < 3000 || (pressedAt && pressedAt.url === tab.url() && Date.now() - pressedAt.at < 5000)) continue;
                const before = did.length;
                if (atHome(tab)) {
                    const note = await homeNote(tab);
                    if (note && note.presses.some((b) => b.does === "key-round")) {
                        await tab.click('#note button[data-do="key-round"]').catch(() => {});
                        did.push(`the one press of Home's note "${note.said}"`);
                    } else if (await tab.locator('#welcome [data-do="sign-in"]:visible').first().isVisible().catch(() => false)) {
                        await tab.locator('#welcome [data-do="sign-in"]:visible').first().click().catch(() => {});
                        did.push(`Home's "Sign in"`);
                    } else if (await tab.locator("#me:visible", { hasText: BAR_CALL }).isVisible().catch(() => false)) {
                        // (Home's bar where nobody is signed in: its one call, by its own words. It starts the dock's round.)
                        await tab.locator("#me:visible", { hasText: BAR_CALL }).click().catch(() => {});
                        did.push(`the bar's own "${BAR_CALL}"`);
                    } else if (!created && (await eAt.page.locator("#create-precision").isVisible().catch(() => false))) {
                        await createToken(eAt.page);
                        created = true;
                        did.push(`"Create token"`);
                    }
                } else if (new URL(tab.url()).host === `supervisor.${root}`) {
                    const go = tab.locator("button.si-btn", { hasText: `Log in as ${E}` });
                    if (await go.isVisible().catch(() => false)) {
                        await go.click().catch(() => {});
                        did.push(`the sign-in page's "Log in as ${E}"`);
                    } else if (!typed && (await tab.locator("#view-welcome:not([hidden]) #start-name").isVisible().catch(() => false))) {
                        await tab.fill("#start-name", E);
                        await tab.click("#btn-create");
                        typed = true;
                        did.push("the name typed on the sign-in page's first screen, and its button");
                    } else if (await visible(tab, "#view-refused:not([hidden]) #btn-refused-retry")) {
                        const says = ((await tab.locator("#btn-refused-retry").innerText().catch(() => "")) ?? "").trim();
                        await tab.click("#btn-refused-retry").catch(() => {});
                        did.push(`the sign-in page's own "${says}"`);
                    }
                }
                if (did.length > before) pressedAt = { url: tab.url(), at: Date.now() };
            }
        } finally {
            stop();
        }
        const round = firstAsked(e);
        const pushes = e.requests.slice(from).filter((r) => new URL(r.url).pathname.endsWith("/push_transaction"));
        const road = !round.asked ? "the tab was never at the sign-in page" : round.docks ? `THE DOCK'S OWN ROUND${round.enter ? " WITH THE FRAME'S REQUEST" : ", without the frame's request"}` : "AN ORDINARY SIGN-IN (not the dock's own round)";
        told.push(`in the first tab, pressed in turn: ${did.join(", ") || "nothing"}. THE ROAD: ${road}${round.asked ? ` (the sign-in page was first asked ${JSON.stringify(round.asked)})` : ""}, by way of ${route(e) || "no address"}; the vault's page on the way: ${grantsSaid(e)}; the passkey: ${JSON.stringify(prompts(e))}, not answered; the tab stands at ${tab.url().slice(0, 120)}; transactions that left the browser from the sign-out on: ${pushes.length}`);
        // (NOTHING TO PRESS, AND NO QUESTION: what this window had asked for and not been answered at the end of the 90 s
        // is said in the step's own line, each request with how long and what is known of it. request-record.mjs `held`.)
        if (!asked && !did.length) {
            const waits = e.unanswered.held();
            told.push(
                waits.length
                    ? `NOTHING A PERSON COULD PRESS WAS FOUND in those 90 s, and ${waits.length} request(s) of this window's own were unanswered at their end: ${waits.slice(0, 6).map((one) => `${one.what}, for ${one.ms} ms (${one.state})`).join(" | ")}${waits.length > 6 ? ` | and ${waits.length - 6} more, each asked later` : ""}`
                    : "NOTHING A PERSON COULD PRESS WAS FOUND in those 90 s, and no request of this window's own was unanswered at their end",
            );
            // (AND WHAT THIS WINDOW SHOWED A PERSON THEN, so that a walk that did not press what is offered is told from a
            // page that offers nothing: Home's note as `homeNote` reads it; the bar's account control (Home ui main.ts
            // `#me`: the call for nobody, an account's menu, or no words and no press while the dock does not know who is
            // there); whether, by the walk's own record of the tab's addresses, this place has had the dock's round to
            // the sign-in page since the sign-out; and a picture of the window as it stands. It fails nothing.)
            const note = await homeNote(tab).catch(() => undefined);
            const bar = await tab
                .evaluate(() => {
                    const me = document.getElementById("me");
                    return me && { says: me.textContent.trim(), call: me.dataset.call === "1", off: me.disabled, seen: me.getClientRects().length > 0 };
                })
                .catch(() => undefined);
            const barSaid = bar ? `${bar.seen ? "" : "NOT SHOWN, "}${bar.call ? "the call" : "an account's menu,"} "${bar.says}"${bar.off ? ", which takes no press" : ""}` : "not found in this window";
            told.push(
                `WHAT THIS WINDOW SHOWED A PERSON THEN: Home's note: ${note ? `"${note.said}", with ${note.presses.map((b) => `"${b.says}"`).join(", ") || "no press of its own"}` : "none"}; the bar's account control: ${barSaid}; since the sign-out the tab was at ${round.asked ? "the sign-in page" : "no sign-in page: this place has had no round of the dock's own in this tab since"}; the picture: ${await snap(e, "after-sign-out-nothing-pressed", { fullPage: false })}`,
            );
            // (AND OF EACH OF THEM THAT IS OF KIND SCRIPT, the frame that asked for it fetches the same address itself, with
            // 10 s to be answered: whether that frame has a way to the host while the script's own request stands, and
            // which workers the browser library lists for its page. signin-lib.mjs `scriptsAskedAgain`; it fails nothing.)
            const again = await scriptsAskedAgain(e);
            if (again.length) told.push(`THE FRAME'S OWN FETCH, for each of them that is of kind script: ${again.join(" | ")}`);
        }
        hold("the person is left at a passkey question within 90 s", asked, true, false);
        hold("passkeys that were to be MADE, not used", prompts(e).create, 0, 1);
        hold("transactions that left the browser before the passkey question", pushes.length, 0, 1);
        if (round.docks && round.enter && e.grants.length) {
            const questions = e.grants.filter((g) => g.kind === "asked");
            check(e.grants[0].kind === "asked" && questions.length === 1 && questions[0].title.includes(`home.${rootName}`) && questions[0].title.includes(E), "the dock's round came with the frame's request after a sign-out, and the vault's own page did not ask, once, for Home and this account");
            told.push("THE STILL-ASKED CASE IS WALKED: the dock's round with the frame's request, after a sign-out, and the vault's own page asked");
        } else {
            const why = !round.asked ? "no round came" : !round.docks ? "an ordinary sign-in came, and not the dock's own round" : !round.enter ? "the dock's round came without the frame's request" : "the dock's round came, and the passkey was asked for before the vault's own page was reached";
            notReached.push(`the dock's round with the frame's request AFTER A SIGN-OUT: ${why}. Held by Supervisor ui src/sign-in/dock-round-note.test.ts, "STILL THE QUESTION: A SIGN-OUT SINCE (the account's epoch was raised, and the vault's record of the grant is behind it). The note is not even asked for"`);
            told.push(`THE STILL-ASKED CASE WAS NOT REACHED: ${why}`);
        }
    } catch (err) {
        not = String(err?.message ?? err).split("\n")[0];
    }
    if (not) notAsRuled.push(`${which}: ${not}`);
    return `${told.join(". ")}. ${not ? `NOT AS THE RULE SAYS: ${not}` : "AS THE RULE SAYS: left at a passkey question, and nothing was sent before it"}`;
});

/** How long a password's form is given to go once the password was sent. */
const FORM_GOES_MS = 10000;
/**
 * Answers the passkey's password wherever a page asks for it (the vault's page, the sign-in page), as a person who
 * knows it does, until stopped. AFTER THE PASSWORD IS SENT THE FORM IS WAITED FOR TO GO (its field no longer shown, or
 * no longer there), for FORM_GOES_MS at most, and no fixed time: a form that is still up after that is answered again,
 * as a person would who saw it stay.
 */
const typesPassword = (p, password) => {
    let busy = false;
    const timer = setInterval(async () => {
        if (busy) return;
        busy = true;
        try {
            for (const [field, input, form] of [["#fb-ask:not([hidden]) #fb-input", "#fb-input", "#fb-form"], ["#view-password:not([hidden]) #pw-input", "#pw-input", "#pw-form"]]) {
                if (!(await visible(p.page, field))) continue;
                await p.page.fill(input, password);
                await p.page.click(`${form} button[type="submit"]`);
                await p.page.waitForSelector(field, { state: "hidden", timeout: FORM_GOES_MS });
                break;
            }
        } catch {
            // Between pages.
        } finally {
            busy = false;
        }
    }, 300);
    return () => clearInterval(timer);
};

// ITS KEY WENT: THE ACCOUNT'S SIGNING KEY IS REPLACED ON ANOTHER DEVICE ("Sign out other devices", in a second
// browser that has the same passkey), while Home's page stands at the wallet in the first. What the first browser
// keeps, in the vault's own storage and under Home's pages, is the key from before: the transaction is not sent, and
// Home takes the tab by itself, by its own round with the frame's request. The vault's own copy is not the one the
// network takes, so THE PASSKEY IS NEEDED IN THIS VISIT, and the vault's own page ASKS before it gives Home's pages
// their keys again: the dock's round takes no question away where the key went (Vault ui enter/again.ts, 1).
// AND THE QUESTION COMES BEFORE THE PASSKEY IS ASKED FOR (Vault ui enter/page.ts `beforePasskey`): Home took the tab by
// itself, so the first thing the person meets on the way says which app is to use which account, and the passkey's
// own sheet, which names neither, comes after their yes. Held by the tab's road: a visit of the vault's page at which
// it ASKED stands earlier than the first visit of the vault's passkey page (`askedBeforePasskey`). A question that
// comes once, but only after the passkey was used, is red at that line.
// (THE PASSKEY IS NEEDED HERE BECAUSE NOTHING IT UNLOCKED IS HELD FOR THIS TAB: the account was made by a sign-up, in
// the vault's own window, which hands the sign-in page no handle of it. Where a passkey was used on the way through
// the sign-in page in the same tab less than ten minutes before, the vault's own page needs none: the two steps after
// this one, of an account that only logged in here.)
// THE TWO BROWSERS HAVE A PASSKEY WITH A TYPED PASSWORD: a passkey of the walk's device that is copied to another
// window no longer gives its secret, and the vault's page then asks for the passkey's password, which a passkey that
// gives its secret never had. A person's two devices have no such limit.
// AND THE OTHER DEVICE'S OWN WAY IN IS A LOG-IN A PERSON PRESSED FOR, INTO AN APP THAT IS NOT THE DOCK: that browser
// is new to the account (its device has the passkey, and its storage nothing), and the person there types the
// account's name on the sign-in page's first screen, on the way into the wallet at its own address, and presses
// "Log in". What the vault's own page did on that way is read as that browser arrives (`typedLogIn`), TOLD in this
// step's line, and HELD IN A STEP OF ITS OWN, the walk's last: this step is about the round that follows the log-in.
/**
 * What the other device's typed log-in into the wallet met (set in the step below, as that browser arrives): what the
 * vault's own page did on the way, the tab's road, and how often the node was asked to keep a note that an account was
 * chosen for an app, and to give one up.
 */
let typedLogIn;
/** `typedLogIn`'s road and notes, in words. */
const typedLogInRoad = () => `the road, visit by visit: ${typedLogIn.road}; the node was asked ${typedLogIn.kept} time(s) to keep a note that an account was chosen for an app, and ${typedLogIn.givenUp} time(s) to give one up`;
/** What the vault's own page did at `typedLogIn`, in words. */
const typedLogInMet = () => `the vault's own page ${typedLogIn.grants.map((one) => `${one.kind === "asked" ? "ASKED" : "SHOWED"} "${one.title}"`).join(", then ") || "neither asked nor showed"}`;
const g = await visitor("G", false);
const g2 = await visitor("G2", false);
await step(g, `ITS KEY WENT: ${G} signs up and creates a token in the wallet in Home; then ${G}'s signing key is replaced ON ANOTHER DEVICE (a second browser with the same passkey: "Sign out other devices") while Home's page stands at the wallet in the first, and "Create token" is pressed there: the transaction is not sent, Home takes the tab by itself by its own round, THE VAULT'S OWN PAGE ASKS, once, AND BEFORE THE PASSKEY IS ASKED FOR, the passkey is used once, and the tab is back at the same place with keys that stand; done again, the token is created. WHAT COMES IS TOLD HERE AS IT IS FOUND, and is held against the rule in the step after the pair`, async () => {
    const which = "the key replaced on another device";
    await signedUpInHome(g, G);
    check(g.password, "the passkey's password was not shown at the sign-up");
    const { page, inHome, n } = await signsInHome(g, G);
    // THE OTHER DEVICE: the same passkey, its password typed; signed in on the way to the wallet; then the key is replaced.
    for (const credential of (await g.cdp.send("WebAuthn.getCredentials", { authenticatorId: g.authenticatorId })).credentials) await g2.cdp.send("WebAuthn.addCredential", { authenticatorId: g2.authenticatorId, credential });
    const entering = atGrantPage(g2);
    try {
        await g2.page.goto(`${SIGN_IN}?app=${wallet}&path=%2F`);
        await welcome(g2.page);
        await g2.page.fill("#start-name", G);
        await buttonSays(g2.page, "Log in");
        await g2.page.click("#btn-create");
        await carryOn(g2, G, { host: `${wallet}.${root}`, password: g.password });
    } finally {
        entering();
    }
    // (WHAT THAT LOG-IN MET, read as the other device arrives and before it does anything more: `typedLogIn`, above.
    // That browser's record is whole here: it was made for this step, and no step began in its window.)
    typedLogIn = {
        grants: g2.grants.map(({ kind, title }) => ({ kind, title })),
        road: roadSaid(g2),
        kept: transit(g2, "chosen").filter((r) => r.method === "PUT").length,
        givenUp: transit(g2, "chosen/take").filter((r) => r.method === "POST").length,
    };
    await g2.page.goto(`${SIGN_IN}?step=manage&app=${wallet}&path=/&account=${G}`);
    await g2.page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await g2.page.locator('#view-manage button:has-text("Sign out other devices")').first().click({ timeout: T });
    const replacing = typesPassword(g2, g.password);
    try {
        await g2.page.waitForFunction(() => (document.getElementById("mg-notice")?.textContent ?? "").includes("Other devices can no longer sign") && document.getElementById("view-manage")?.hidden === false, null, { timeout: 90000 });
    } finally {
        replacing();
    }
    const changed = Date.now();
    g.log.length = 0;
    g.visited.length = 0;
    g.grants.length = 0;
    g.requests.length = 0;
    const stop = atGrantPage(g);
    const typing = typesPassword(g, g.password);
    let found;
    try {
        found = await afterTheChange(g, page, inHome, n, changed);
    } finally {
        typing();
        stop();
    }
    const { came, pressed } = found;
    // (The road, read as the round ends and before anything more is done in Home.)
    const road = roadSaid(g);
    const before = askedBeforePasskey(g);
    const said = `${await foundSaid(g, page, n, found)}; THE ROAD, VISIT BY VISIT: ${road}`;
    let not;
    try {
        check(pressed, "Home's page moved by itself before anything was pressed");
        check(came.kind === "taken", "the tab was not taken by itself");
        check(came.docks, "the tab was taken by another address than the dock's own round");
        check(came.asked.why === "no-key", `the round's address says its cause as ${JSON.stringify(came.asked.why)}, and this device has no key the network takes`);
        check(came.back, "the tab did not come back to the same place in Home");
        check(/^[A-Za-z0-9_-]{111}$/.test(came.enter), `the frame's request in the round's address is ${came.enter.length} characters`);
        // THE PASSKEY, ONCE: it makes the vault take the account's present key.
        check(prompts(g).get === 1 && prompts(g).create === 0, `the passkey was asked for ${prompts(g).get} time(s), and made ${prompts(g).create} time(s)`);
        // THE QUESTION, ONCE: the vault's own copy needed the passkey in this visit.
        const questions = g.grants.filter((q) => q.kind === "asked");
        check(questions.length === 1 && questions[0].title.includes(`home.${rootName}`) && questions[0].title.includes(G), `the vault's own page asked ${questions.length} time(s) on the way (${questions.map((q) => `"${q.title}"`).join(", ") || "nothing"}): where the key went it asks once, for Home and this account`);
        // AND BEFORE THE PASSKEY: the question is what the person meets first, not the passkey's own sheet. (Held
        // after the line above here, and BEFORE it in the step below: where the page did not ask at all, this step is
        // red at "asked 0 time(s)" and that one at this line, so that each of the two lines is seen red.)
        check(before, `the vault's own page did not ask BEFORE the passkey was asked for (it asked ${questions.length} time(s) on the way; the road, visit by visit: ${road}): where the key went the question comes before the passkey`);
        const placed = grantsIn(await vaultKeeps(g), HOME);
        check(placed.length === 1 && placed[0].app === "home", "no copy for Home is under Home's pages after the round");
        check((await keyMarks(g.page)).includes(G), "Home's tab does not keep the account as taken after the round");
        // (Signed with the PRESENT key: the network takes it.)
        await doneAgainInHome(g, page, G, n);
    } catch (err) {
        not = String(err?.message ?? err).split("\n")[0];
    }
    if (not) notAsRuled.push(`${which}: ${not}`);
    return `the other device was logged in to by the name typed, on the way into ${wallet} (TOLD HERE, and held in the walk's last step): ${typedLogInMet()}; ${typedLogInRoad()}. Then the key was replaced on the other device. ${said}. ${not ? `NOT AS THE RULE SAYS: ${not}` : "AS THE RULE SAYS; and done again in Home: the token is created with the present key, the passkey not asked for again, and Home let its mark go"}`;
});

/**
 * A PART OF A STEP THAT ONLY MAKES THE STATE THE STEP IS ABOUT (`what`): where it fails, the failure says that it is
 * the walk's own preparation and that the round the step holds was not begun, so that it is not read as that round's.
 */
const preparing = async (what, run) => {
    try {
        return await run();
    } catch (err) {
        throw new Error(`IN THE STEP'S OWN PREPARATION (${what}), BEFORE THE ROUND IT HOLDS WAS BEGUN: ${String(err?.message ?? err).split("\n")[0]}`);
    }
};

// ITS KEY WENT, AND THE ACCOUNT WAS NOT MADE IN THIS BROWSER: it was made in ANOTHER browser, and this one LOGGED IN as
// it on the sign-in page, with the same passkey (its password typed), on the way into Home. In the step above the
// account is made in the browser whose key goes, and the vault's frame under the sign-in pages there was handed the
// account's signing key by the vault's own page at the sign-up (gofractally/psibase#3252). HERE THAT FRAME TOOK THE KEY
// AT A LOG-IN, on the sign-in page itself: the state of an account a person uses on a second device. The other browser
// then replaces the signing key ("Sign out other devices"), and what this one keeps, in the vault's own storage, under
// the sign-in pages and under Home's pages, is the key from before.
// WHAT IS HELD OF EVERY SUCH ROUND (`keyWentWhereLoggedIn`): the transaction is not sent, Home takes the tab by itself
// by its own round with the frame's request, THE VAULT'S OWN PAGE ASKS, ONCE, FOR HOME AND THIS ACCOUNT, AND BEFORE
// ANY PASSKEY IS ASKED FOR, and the tab is back at the same place with a copy of the keys under Home's pages.
// WHAT FOLLOWS THE PERSON'S YES IS THE VAULT'S TEN-MINUTE RULE (Vault ui src/enter/page.ts `ownCopy`, that page's step
// 1; src/passkey/held.ts). A log-in on the sign-in page uses the passkey on the vault's passkey page. What it unlocked
// is kept in the vault's own storage for ten minutes, and the tab keeps its handle for as long (Supervisor ui
// src/sign-in/passkey.ts `lastHandle`), which the sign-in page hands to the vault's own page in every round. INSIDE
// THOSE TEN MINUTES the vault's own page makes the account's PRESENT key from it, with the network's numbers: THE YES
// IS ENOUGH, the passkey is not asked for again, and no screen is only shown. ONCE THEY ARE OVER, OR IN A TAB THAT
// KEEPS NO SUCH HANDLE, the yes is followed by the passkey, ONCE, and the page then shows which app can now use which
// account.
// TWO STEPS, ONE FOR EACH END:
//   - THE TAB OF THE LOG-IN, the first. It holds the rule BY THE WALK'S OWN CLOCK, read as the passkey is asked for
//     at the log-in in this tab (`passkeyAskedIn`) and as "Create token" is pressed (`afterTheChange`). UNDER 9
//     MINUTES between the two: HELD, the passkey is not asked for and no screen is only shown. OVER 11 MINUTES: HELD,
//     the passkey once, and then shown. BETWEEN: TOLD, NOT HELD (the pages count their ten minutes from a moment
//     after the walk's first reading and look at them a moment after its second: a minute either side is left to
//     that). The time between the two is told in every case, and so is the age of the tab's own note
//     (`handleNoteAge`: an instrument, and nothing the step holds).
//   - A TAB THAT NEVER USED THE PASSKEY, the second: the key is replaced in the other browser ONCE MORE, and the same
//     press is made in a NEW tab of this one, which keeps no handle (held, in the step's preparation). HELD: the
//     passkey once, and then shown. Whether the passkey's request named the passkey wanted is told, not held.
// (THE ACCOUNT MADE IN THIS BROWSER, the step above, is at that second end too, and is held there: see its own words.)
// AND "DONE AGAIN IN HOME" IS TRIED IN EVERY CASE in which the tab is back at the wallet, whatever the lines before
// it said, and HELD: the token is created, with the key that was placed, which the network takes only if it is the
// account's present one, and the passkey is not asked for again.
// TOLD, NOT HELD: the road visit by visit (`roadSaid`), and how often the node was asked in the round to keep a note
// that the account was chosen for an app, and to give one up (nobody pressed for Home in these rounds: Home took the
// tab by itself).
// WHAT IS DONE BEFORE THE KEY GOES IS THE WALK'S OWN PREPARATION (`preparing`): a failure there says so.
/**
 * "Sign out other devices" IS PRESSED FOR `name` IN `other`'s BROWSER, on the sign-in page's own screen for the
 * account, and the passkey's password typed where it is asked for: the account's signing key is replaced there, and
 * every other device keeps the key from before.
 */
const keyReplacedIn = async (other, name, password) => {
    await other.page.goto(`${SIGN_IN}?step=manage&app=${wallet}&path=/&account=${name}`);
    await other.page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await other.page.locator('#view-manage button:has-text("Sign out other devices")').first().click({ timeout: T });
    const replacing = typesPassword(other, password);
    try {
        await other.page.waitForFunction(() => (document.getElementById("mg-notice")?.textContent ?? "").includes("Other devices can no longer sign") && document.getElementById("view-manage")?.hidden === false, null, { timeout: 90000 });
    } finally {
        replacing();
    }
};
/**
 * THE WALK'S OWN CLOCK AS A PASSKEY IS ASKED FOR IN `p`'s TAB WHILE `run` RUNS: read as the page says that it asks
 * the device (the line every page of a visitor writes before it does, signin-lib.mjs `person`). The last time, where
 * it asked more than once; nothing where it never asked.
 */
const passkeyAskedIn = async (p, run) => {
    const tab = p.page;
    let at;
    const heard = (said) => {
        if (said.text().startsWith("PASSKEY_PROMPT get ")) at = Date.now();
    };
    tab.on("console", heard);
    try {
        await run();
    } finally {
        tab.off("console", heard);
    }
    return at;
};
/**
 * HOW OLD THE TAB'S OWN NOTE OF WHAT A PASSKEY LAST UNLOCKED IS, in ms (Supervisor ui src/sign-in/passkey.ts
 * `lastHandle`: the tab's own storage under the sign-in pages), read through the supervisor's frame under Home's page
 * as the sign-in page's other notes are (`signInNotes`). null: the tab keeps none. ONLY THE NOTE'S TIME LEAVES THE
 * PAGE: the handle it keeps is not read out. THE WALK'S INSTRUMENT: a step says by it which end of the ten-minute rule
 * a take walked, and holds by it only that a new tab keeps none.
 */
const handleNoteAge = async (tab) =>
    (await supervisorUnderHome(tab)).evaluate((key) => {
        try {
            const at = JSON.parse(window.sessionStorage.getItem(key) ?? "null")?.at;
            return typeof at === "number" ? Date.now() - at : null;
        } catch {
            return null;
        }
    }, "psibase.sign-in.last-handle.v1");
/** The two ends of the ten-minute rule as the walk holds them, by its own clock: under the first the yes is enough, over the second the passkey follows it. */
const YES_UNDER_MS = 9 * 60 * 1000;
const PASSKEY_OVER_MS = 11 * 60 * 1000;
/** What followed the person's yes in a key round, as the two ends of the rule count it. */
const followed = (asked, made, shown, shownAfterPasskey) => ({ "the passkey asked for": asked, "a passkey made": made, "screens the vault's own page only showed": shown, "of them after the passkey's page": shownAfterPasskey });
/** THE YES IS ENOUGH: no passkey, and nothing only shown. */
const YES_IS_ENOUGH = followed(0, 0, 0, 0);
/** THEN THE PASSKEY: asked for once, none made, and the page shows once, after it. */
const THEN_THE_PASSKEY = followed(1, 0, 1, 1);
/** `followed`, as the round in `p`'s tab went: the passkey's requests (`prompts`), and what the vault's own page only showed, by where in the tab's road that was. */
const followedIn = (p) => {
    const passkeyPage = p.visited.findIndex((u) => pageOf(u) === "vault/passkey.html");
    const shown = p.grants.filter((g) => g.kind === "shown");
    return followed(prompts(p).get, prompts(p).create, shown.length, passkeyPage < 0 ? 0 : shown.filter((g) => g.visit > passkeyPage).length);
};
/**
 * THE ROUND AFTER THE KEY WENT, FOR THE ACCOUNT THAT ONLY LOGGED IN HERE (the two steps below): from the moment the key
 * was replaced in the other browser. `at`: the wallet's page in Home in `p`'s tab (`signsInHome`). What Home's page
 * does by itself is looked at, "Create token" is pressed, and what comes is read (`afterTheChange`), the vault's own
 * page and the passkey's password answered as a person does. Then, noted under `which` where it is not so:
 *   - WHAT IS HELD OF EVERY SUCH ROUND (the words above the steps), the question first among it;
 *   - WHAT FOLLOWED THE YES, by `ruleAt`, which is given the walk's clock at the press and says which end of the
 *     ten-minute rule is held (`wanted`, with the other end as `fault`: `hold`), or that none is (`said` alone);
 *   - AND DONE AGAIN IN HOME, tried wherever the tab is back at the wallet, whatever the lines before it said.
 * Gives the step's words (`line`), and whether done again in Home went through (`signs`).
 */
const keyWentWhereLoggedIn = async (p, name, password, { page, inHome, n }, which, ruleAt) => {
    const changed = Date.now();
    p.log.length = 0;
    p.visited.length = 0;
    p.grants.length = 0;
    p.requests.length = 0;
    const stop = atGrantPage(p);
    const typing = typesPassword(p, password);
    let found;
    try {
        found = await afterTheChange(p, page, inHome, n, changed);
    } finally {
        typing();
        stop();
    }
    const { came, pressed } = found;
    // (The road, the counts and the notes, read as the round ends and before anything more is done in Home.)
    const road = roadSaid(p);
    const before = askedBeforePasskey(p);
    const did = followedIn(p);
    const kept = transit(p, "chosen").filter((r) => r.method === "PUT").length;
    const givenUp = transit(p, "chosen/take").filter((r) => r.method === "POST").length;
    const rule = ruleAt(found.pressedAt ?? changed);
    const said = `${await foundSaid(p, page, n, found)}; THE ROAD, VISIT BY VISIT: ${road}; AFTER THE YES: ${JSON.stringify(did)}. ${rule.said}. TOLD, NOT HELD: in the round the node was asked ${kept} time(s) to keep a note that an account was chosen for an app, and ${givenUp} time(s) to give one up`;
    let not;
    try {
        check(pressed, "Home's page moved by itself before anything was pressed");
        check(came.kind === "taken", "the tab was not taken by itself");
        check(came.docks, "the tab was taken by another address than the dock's own round");
        check(came.asked.why === "no-key", `the round's address says its cause as ${JSON.stringify(came.asked.why)}, and this device has no key the network takes`);
        check(came.back, "the tab did not come back to the same place in Home");
        check(/^[A-Za-z0-9_-]{111}$/.test(came.enter), `the frame's request in the round's address is ${came.enter.length} characters`);
        // THE QUESTION FIRST: it is what the person meets first, before any passkey is asked for. (Held FIRST of the two
        // lines here, and second in the step of the account made in this browser: see there.)
        const questions = p.grants.filter((q) => q.kind === "asked");
        check(before, `the vault's own page did not ask BEFORE the passkey was asked for (it asked ${questions.length} time(s) on the way; the road, visit by visit: ${road}): where the key went the question comes first`);
        // AND ONCE, for Home and this account.
        check(questions.length === 1 && questions[0].title.includes(`home.${rootName}`) && questions[0].title.includes(name), `the vault's own page asked ${questions.length} time(s) on the way (${questions.map((q) => `"${q.title}"`).join(", ") || "nothing"}): where the key went it asks once, for Home and this account`);
        // WHAT FOLLOWED THE YES: the end of the ten-minute rule this round is at, where it is at one.
        if (rule.wanted) hold(rule.what, did, rule.wanted, rule.fault);
        const placed = grantsIn(await vaultKeeps(p), HOME);
        check(placed.length === 1 && placed[0].app === "home", "no copy for Home is under Home's pages after the round");
        check((await keyMarks(p.page)).includes(name), "Home's tab does not keep the account as taken after the round");
    } catch (err) {
        not = String(err?.message ?? err).split("\n")[0];
    }
    if (not) notAsRuled.push(`${which}: ${not}`);
    // DONE AGAIN IN HOME, IN EVERY CASE IN WHICH THE TAB IS BACK AT THE WALLET, whatever was noted above: the token is
    // created with the key that was placed (the network takes it: it is the present one), the passkey is not asked for
    // again, and Home lets its mark go. Noted in a line of its own where it is not so.
    let again = "DONE AGAIN IN HOME WAS NOT TRIED: the tab is not back at the wallet in Home";
    let signs = false;
    if (came.kind === "taken" && came.back) {
        try {
            await doneAgainInHome(p, page, name, n);
            signs = true;
            again = "AND DONE AGAIN IN HOME: the token is created with the present key, the passkey not asked for again, and Home let its mark go";
        } catch (err) {
            const why = String(err?.message ?? err).split("\n")[0];
            notAsRuled.push(`${which}, done again in Home: ${why}`);
            again = `DONE AGAIN IN HOME, NOT AS THE RULE SAYS: ${why}`;
        }
    }
    return { line: `${said}. ${not ? `THE ROUND, NOT AS THE RULE SAYS: ${not}` : "THE ROUND, AS THE RULE SAYS"}. ${again}`, signs };
};
/** Whether the first of the two steps below ended with this device signing in Home: the second begins only then. */
let loggedInSigns = false;
const h = await visitor("H", false);
const h2 = await visitor("H2", false);
await step(h, `ITS KEY WENT, AND THE ACCOUNT WAS NOT MADE IN THIS BROWSER: ${H} signs up in ANOTHER browser; this one LOGS IN as ${H} on the sign-in page with the same passkey, on the way into Home, and creates a token in the wallet in Home; then ${H}'s signing key is replaced in the other browser ("Sign out other devices") while Home's page stands at the wallet in this one, and "Create token" is pressed here, IN THE TAB OF THE LOG-IN: the transaction is not sent, Home takes the tab by itself by its own round, THE VAULT'S OWN PAGE ASKS, once, AND BEFORE ANY PASSKEY IS ASKED FOR; THEN, INSIDE TEN MINUTES OF THE LOG-IN'S PASSKEY IN THIS TAB, THE YES IS ENOUGH (the passkey is not asked for again, and no screen is only shown), AND OTHERWISE THE PASSKEY IS ASKED FOR, once, and the page then shows; the tab is back at the same place with keys that stand, and done again, the token is created. WHAT COMES IS TOLD HERE AS IT IS FOUND (with the walk's own clock, the road visit by visit, and how often the node was asked to keep a note that the account was chosen: told, not held), and is held against the rule in the step after the pair`, async () => {
    const which = "the key replaced on another device, for an account that logged in here";
    /** The walk's own clock as the passkey was asked for at the log-in, in this tab (`passkeyAskedIn`). */
    let usedAt;
    const at = await preparing(`${H} made in the other browser, logged in to in this one on the sign-in page, and a token created in the wallet in Home`, async () => {
        // THE OTHER BROWSER makes the account: its sign-up ends in Home there.
        await signedUpInHome(h2, H);
        check(h2.password, "the passkey's password was not shown at the sign-up");
        // THIS BROWSER: the same passkey, its password typed; LOGGED IN on the sign-in page, on the way into Home.
        for (const credential of (await h2.cdp.send("WebAuthn.getCredentials", { authenticatorId: h2.authenticatorId })).credentials) await h.cdp.send("WebAuthn.addCredential", { authenticatorId: h.authenticatorId, credential });
        const entering = atGrantPage(h);
        try {
            usedAt = await passkeyAskedIn(h, async () => {
                await h.page.goto(`${SIGN_IN}?app=home&path=%2F`);
                await welcome(h.page);
                await h.page.fill("#start-name", H);
                await buttonSays(h.page, "Log in");
                await h.page.click("#btn-create");
                await carryOn(h, H, { host: `home.${root}`, password: h2.password });
                await arrived(h.page, "home");
            });
        } finally {
            entering();
        }
        check(usedAt !== undefined, "the walk did not see the passkey asked for at the log-in, in this tab: its clock has nothing to count the ten minutes from");
        check((await sessionSub(h, "home")) === H, `after the log-in, Home's session in this browser is ${await sessionSub(h, "home")}`);
        return signsInHome(h, H);
    });
    await preparing(`"Sign out other devices" pressed for ${H} in the other browser`, () => keyReplacedIn(h2, H, h2.password));
    // (TOLD, NOT HELD: how old the tab's own note of what the passkey unlocked is as the key goes.)
    const note = await handleNoteAge(h.page).catch(() => undefined);
    const round = await keyWentWhereLoggedIn(h, H, h2.password, at, which, (pressedAt) => {
        const between = pressedAt - usedAt;
        const clock = `THE WALK'S OWN CLOCK: the log-in's passkey was asked for in this tab ${between} ms before "Create token" was pressed; the tab's own note of what a passkey last unlocked, as the key went: ${note === undefined ? "could not be read" : note === null ? "the tab keeps none" : `${note} ms old`}`;
        if (between < YES_UNDER_MS) return { said: `${clock}. UNDER 9 MINUTES, so HELD: the yes is enough, the passkey is not asked for again and no screen is only shown`, what: `what followed the yes, ${between} ms after the log-in's passkey in this tab (under 9 minutes: the yes is enough)`, wanted: YES_IS_ENOUGH, fault: THEN_THE_PASSKEY };
        if (between > PASSKEY_OVER_MS) return { said: `${clock}. OVER 11 MINUTES, so HELD: the yes is followed by the passkey, once, and the page then shows`, what: `what followed the yes, ${between} ms after the log-in's passkey in this tab (over 11 minutes: the passkey, once, and then shown)`, wanted: THEN_THE_PASSKEY, fault: YES_IS_ENOUGH };
        return { said: `${clock}. BETWEEN 9 AND 11 MINUTES, so what followed the yes is TOLD AND NOT HELD` };
    });
    loggedInSigns = round.signs;
    return `${H} was made in the other browser and logged in to here; its key was replaced on the other. ${round.line}`;
});

// ITS KEY WENT ONCE MORE, IN A TAB THAT NEVER USED THE PASSKEY: the other end of the ten-minute rule, made on purpose
// (the words above the step before this one). The tab of the log-in is closed and A NEW TAB of the same browser is
// opened at the wallet in Home: Home is the account there too (the browser's session, and the keys under Home's pages
// that the round before placed), a token is created, and THE NEW TAB KEEPS NO NOTE OF WHAT A PASSKEY UNLOCKED (held,
// in the step's preparation: `handleNoteAge`). Then the other browser replaces the signing key ONCE MORE, and "Create
// token" is pressed in the new tab. Home takes a tab by itself once for an account (the tab's own list), and this tab
// was never taken. HELD: the vault's own page asks, once, and before the passkey is asked for; THE PASSKEY IS USED
// ONCE; the page then SHOWS; the tab is back at the same place; done again, the token is created with the present
// key. TOLD, NOT HELD: whether the passkey's request named the passkey wanted (`narrowed`, in the round's words).
// (THE WALK'S DEVICE: a passkey is one page's there, so the new tab is given the device's passkeys as a sign-up's
// window is, signup-steps.mjs `equip`, and the walk's ears. A person's browser has one device for every tab.)
// NOT BEGUN where the step before ended with this device not signing in Home (`loggedInSigns`): what a new tab would
// meet there is another state, and the step says so and walks nothing.
await step(h, `ITS KEY WENT ONCE MORE, IN A TAB THAT NEVER USED THE PASSKEY: ${H}, which only logged in to this browser, is at the wallet in Home in A NEW TAB of it (the tab of the log-in is closed) and creates a token there; then ${H}'s signing key is replaced in the other browser once more ("Sign out other devices"), and "Create token" is pressed in the new tab: the transaction is not sent, Home takes the tab by itself by its own round, THE VAULT'S OWN PAGE ASKS, once, AND BEFORE THE PASSKEY IS ASKED FOR, THE PASSKEY IS USED ONCE, the page then SHOWS, and the tab is back at the same place with keys that stand; done again, the token is created. WHAT COMES IS TOLD HERE AS IT IS FOUND (with the road visit by visit, and whether the passkey's request named the passkey wanted: told, not held), and is held against the rule in the step after the pair`, async () => {
    const which = "the key replaced on another device once more, in a tab that never used the passkey";
    if (!loggedInSigns) return notBegun(which, "in the tab of the log-in, the step before this one, done again in Home did not go through: what this device signs with is not known, and a new tab would not begin where this step must");
    const at = await preparing(`a new tab of this browser at the wallet in Home as ${H}, a token created there, and no note in the tab of what a passkey unlocked`, async () => {
        const first = h.page;
        const tab = await h.context.newPage();
        Object.assign(h, await equip(h, tab, false, { cdp: h.cdp, authenticatorId: h.authenticatorId }));
        h.page = tab;
        await first.close();
        const stands = await signsInHome(h, H);
        check((await sessionSub(h, "home")) === H, `in the new tab, Home's session in this browser is ${await sessionSub(h, "home")}`);
        const note = await handleNoteAge(h.page);
        check(note === null, `the new tab keeps a note of what a passkey unlocked, ${note} ms old: it is not a tab that never used the passkey`);
        return stands;
    });
    await preparing(`"Sign out other devices" pressed for ${H} in the other browser once more`, () => keyReplacedIn(h2, H, h2.password));
    const round = await keyWentWhereLoggedIn(h, H, h2.password, at, which, () => ({
        said: "THIS TAB NEVER USED THE PASSKEY (it keeps no note of what one unlocked), so HELD: the yes is followed by the passkey, once, and the page then shows",
        what: "what followed the yes, in a tab that never used the passkey (the passkey, once, and then shown)",
        wanted: THEN_THE_PASSKEY,
        fault: YES_IS_ENOUGH,
    }));
    return `${H}'s key was replaced on the other browser once more, and the press was made in a new tab of this one. ${round.line}`;
});

// NOT RUN YET: written by reading; the first take that walks this step takes this line and the label's mark out.
// AFTER A SIGN-OUT, WHAT A PASSKEY UNLOCKED BEFORE IT OPENS NOTHING (gofractally/psibase#3451). What a passkey unlocks
// is held by the vault for ten minutes under a handle, which the sign-in page keeps for the tab and hands to the
// vault's own page in that page's address. Signing out did not end it: for the rest of the ten minutes whoever sat
// down at the machine could open the vault's own page by an address with the tab's handle and be given the account's
// keys for an app on one yes. NOW EVERY HOLD IS SEALED UNDER A SECRET OF ITS OWN, kept in a cookie of the vault's host
// (`__Host-VH-<id>`), AND A SIGN-OUT REMOVES THEM ALL (Vault ui src/enter/epoch.ts `raiseEpoch`, passkey/held.ts).
// THE STEP, in the tab of the account that only logged in to this browser:
//   1. ITS OWN PREPARATION. The account signs out in Home's own menu and logs in again on the sign-in page (the
//      passkey, once): the tab now keeps a handle that is seconds old, and the account is in Home.
//   2. It signs out in Home's own menu once more. TOLD, NOT HELD: the account's epoch, and the cookies of the vault's
//      host that hold a hold's secret, BY NAME AND NUMBER AND NEVER A VALUE, before and after that sign-out.
//   3. The vault's own page is opened for Home as the account BY AN ADDRESS ALONE, which carries the tab's own handle
//      (`onWithTabsHandle`: the handle never leaves the page), the numbers of the account's keys as the sign-in page
//      itself wrote them at the log-in of 1 (the walk's record of the tab's addresses), a request for an app's pages
//      and one for the sign-in pages' own copy, as any page can write them. HELD: it ASKS FIRST; declined, nothing is
//      handed over and no passkey is used; TOLD YES, THE PASSKEY IS ASKED FOR, ONCE, and then the keys are handed over.
//      (Wrong expectation, PLANTS=1: the passkey asked for 0 times, which is what the pages did before the mend.)
// NOT REACHED, and nothing held, where the tab keeps no handle as 3 begins: the walk's last lines say so.
// What fails here is noted as the steps of Home's own pair note theirs, and held in the step after this one.
/** "Sign out", pressed in Home's own menu in `tab`, as a person does it there: until Home's page stands for nobody. */
const signedOutInHomesMenu = async (tab) => {
    await tab.goto(`${HOME}/`);
    await tab.click("#me", { timeout: T });
    await tab.waitForSelector("#panel-me.open", { timeout: T });
    await tab.locator('#panel-me.open [data-do="sign-out"]:visible').first().click({ timeout: T });
    for (const end = Date.now() + 60000; ; ) {
        if (new URL(tab.url()).host === `home.${root}` && (await tab.evaluate(() => window.__home && window.__home.account === null).catch(() => false))) return;
        if (Date.now() > end) throw new Error(`signing out in Home's own menu did not end in Home as nobody: the tab is at ${noHandle(tab.url()).slice(0, 120)}`);
        if (await tab.locator("#leave-go").isVisible().catch(() => false)) await tab.click("#leave-go").catch(() => {});
        await tab.waitForTimeout(300);
    }
};
/** The sign-in page, on the way into Home, and what it offers a person who was `name` here before is pressed ("Log in as …", or the name typed on its first screen): until the tab is in Home. */
const loggedInAgainIntoHome = async (p, name, password) => {
    const entering = atGrantPage(p);
    try {
        await p.page.goto(`${SIGN_IN}?app=home&path=%2F`);
        const go = p.page.locator("button.si-btn", { hasText: `Log in as ${name}` });
        for (const end = Date.now() + T; ; await p.page.waitForTimeout(200)) {
            if (await go.isVisible().catch(() => false)) {
                await go.click();
                break;
            }
            if (await visible(p.page, "#view-welcome:not([hidden]) #start-name")) {
                await p.page.fill("#start-name", name);
                await buttonSays(p.page, "Log in");
                await p.page.click("#btn-create");
                break;
            }
            if (Date.now() > end) throw new Error(`the sign-in page offered neither "Log in as ${name}" nor its first screen`);
        }
        await carryOn(p, name, { host: `home.${root}`, password });
        await arrived(p.page, "home");
    } finally {
        entering();
    }
};
/** THE COOKIES OF THE VAULT'S HOST THAT HOLD A HOLD'S SECRET, BY NAME: the walk reads no value of one. */
const holdSecretNames = async (p) => (await p.context.cookies(VAULT)).map((cookie) => cookie.name).filter((name) => name.startsWith("__Host-VH-"));
const namesSaid = (names) => (names.length ? `${names.length} (${names.join(", ")})` : "none");
await step(h, `(NOT RUN YET, written by reading) AFTER A SIGN-OUT, WHAT A PASSKEY UNLOCKED BEFORE IT OPENS NOTHING: ${H} signs out in Home's own menu and logs in again on the sign-in page (the passkey, once), so that this tab keeps a handle that is seconds old; then ${H} signs out in Home's own menu once more, and the vault's own page is opened for Home as ${H} BY AN ADDRESS ALONE that carries the tab's own handle and the numbers of the account's keys, with a request for an app's pages and one for the sign-in pages' own copy, as any page can write them: IT ASKS FIRST; declined, nothing is handed over and no passkey is used; TOLD YES, THE PASSKEY IS ASKED FOR, ONCE, and then the keys are handed over. TOLD, NOT HELD: the account's epoch, and the cookies of the vault's host that hold a hold's secret (by name and number, never a value), before and after that sign-out. What comes is told here as it is found, and is held against the rule in the step after this one`, async () => {
    const which = "what a passkey unlocked before a sign-out";
    const told = [];
    let not;
    try {
        const numbers = await preparing(`${H} signed out in Home's own menu and logged in again on the sign-in page, in this tab`, async () => {
            await signedOutInHomesMenu(h.page);
            h.log.length = 0;
            h.visited.length = 0;
            await loggedInAgainIntoHome(h, H, h2.password);
            check((await sessionSub(h, "home")) === H, `after the log-in, Home's session in this browser is ${await sessionSub(h, "home")}`);
            // THE NUMBERS OF THE ACCOUNT'S KEYS, as the sign-in page itself wrote them into the address of the vault's
            // own page at this log-in (the walk's record of the tab's addresses; the handle is not in that record).
            const own = h.visited.map((u) => new URL(u)).findLast((u) => u.host === `vault.${root}` && u.pathname === "/grant.html" && u.searchParams.get("account") === H);
            const owner = own?.searchParams.get("owner") ?? "";
            const active = own?.searchParams.get("active") ?? "";
            check(/^\d+$/.test(owner) && /^\d+$/.test(active), `at the log-in the sign-in page ${own ? `sent the tab to the vault's own page with the numbers ${JSON.stringify({ owner, active })}` : "did not send the tab to the vault's own page"}: by way of ${route(h)}`);
            return { owner, active, withHandle: own.searchParams.has("pk"), used: prompts(h).get };
        });
        told.push(`logged in again on the sign-in page: the passkey was asked for ${numbers.used} time(s); the sign-in page sent the tab to the vault's own page ${numbers.withHandle ? "with" : "WITHOUT"} a handle, and with the numbers ${numbers.owner} and ${numbers.active} of the account's keys`);
        const epochBefore = await epochOf(h, H);
        const secretsBefore = await holdSecretNames(h);
        await preparing(`${H} signed out in Home's own menu once more`, () => signedOutInHomesMenu(h.page));
        told.push(`signed out in Home's own menu: the account's epoch ${epochBefore} -> ${await epochOf(h, H)}; the cookies of the vault's host that hold a hold's secret: ${namesSaid(secretsBefore)} before the sign-out, ${namesSaid(await holdSecretNames(h))} after it`);
        const toPasskey = (p) => p.visited.some((u) => new URL(u).pathname === "/passkey.html" && new URL(u).searchParams.get("do") === "get");
        const withHandle = { account: H, owner: numbers.owner, active: numbers.active, withTabsHandle: true };
        h.log.length = 0;
        const did = await openGrantPage(h, "home", (await forgedRequest()).request, false, (await forgedRequest()).request, withHandle);
        if (!did.handed) {
            notReached.push(`the vault's own page opened by an address with the tab's own handle AFTER A SIGN-OUT: the tab kept no handle of what a passkey unlocked as that began. Held where a held unlock is kept by Vault ui src/passkey/held-secret.test.ts, "HELD, THEN THE ACCOUNT IS SIGNED OUT, THEN TAKEN: nothing, and the record is removed"; that the vault's own page takes what is held by that road alone is by reading (Vault ui src/enter/page.ts)`);
            return `${told.join(". ")}. NOT REACHED: the tab kept no handle of what a passkey unlocked, and the vault's own page was not opened: nothing is held`;
        }
        check(did.showed.join() === "asked" && did.sealed === null && did.carried === null && did.error === "declined", `declined: ${inShort(did)}`);
        check(!toPasskey(h) && prompts(h).get === 0, `declined, and the passkey was used all the same: ${JSON.stringify(prompts(h))}; ${route(h)}`);
        h.log.length = 0;
        // (This account's passkey has a password, typed wherever the passkey is used: `visitor`.)
        const typing = typesPassword(h, h2.password);
        let again;
        try {
            again = await openGrantPage(h, "home", (await forgedRequest()).request, true, (await forgedRequest()).request, withHandle);
        } finally {
            typing();
        }
        told.push(`the vault's own page, opened by an address with the tab's own handle: declined, it ${did.showed.join(", then ")} and handed nothing over; told yes, it ${again.showed.join(", then ")}, the passkey was asked for ${prompts(h).get} time(s), by way of ${route(h)}: ${inShort(again)}`);
        // (Wrong expectation: the passkey not asked for, which is what a handle from before the sign-out bought before the mend.)
        hold("after a sign-out, told yes at the vault's own page opened with the tab's own handle from before it: how often the passkey was asked for", prompts(h).get, 1, 0);
        check(toPasskey(h) && prompts(h).create === 0, `told yes, the vault's page did not send the tab to the passkey's page, or a passkey was made: ${JSON.stringify(prompts(h))}; ${route(h)}`);
        check(again.showed[0] === "asked" && !!again.sealed && again.carried?.length === sealedKeyLength(H) && !again.error, `told yes: ${inShort(again)}`);
    } catch (err) {
        not = String(err?.message ?? err).split("\n")[0];
    }
    if (not) notAsRuled.push(`${which}: ${not}`);
    return `${told.join(". ")}${told.length ? ". " : ""}${not ? `NOT AS THE RULE SAYS: ${not}` : "AS THE RULE SAYS: it asked first; declined, nothing was handed over and no passkey used; told yes, the passkey once, and then the keys"}`;
});

await step(f, "HOME'S OWN PAIR, AND WHAT FOLLOWS IT, ARE AS THE RULE SAYS: where this device could not sign, the transaction was not sent, Home took the tab by itself, once, by its own round, and brought it back to the same place with keys that stand, the vault's own page asking only where it must; where the account's key had been replaced on another device it asked first, and then, inside ten minutes of the passkey's last use in that tab, the person's yes was enough, and otherwise their passkey was asked for, once; done again, it went through; a round that went well bought the next, a round that was left bought none and the note's press made it; an address typed by hand asked for nothing; after a sign-out the person was left at a passkey question with nothing sent; and what a passkey unlocked before a sign-out opened nothing after it", async () => {
    check(notAsRuled.length === 0, notAsRuled.join(" | "));
    return "all of them";
});

// A LOG-IN A PERSON PRESSED FOR, INTO AN APP THAT IS NOT THE DOCK: THE VAULT'S OWN PAGE SHOWS, AND DOES NOT ASK. The
// person typed the account's name on the sign-in page's first screen and pressed "Log in", on the way into the wallet
// at its own address, in a browser new to the account, whose device has its passkey: the other device of the step
// "ITS KEY WENT", where the log-in is made and what it met is read (`typedLogIn`). The press is their choice of the
// account for the app, and the sign-in page says so to the vault's own page, which then SHOWS "<app> can now use
// <account>", once, and asks nothing.
// THE SIGN-IN PAGE SAYS IT ONLY FOR A LOG-IN A PERSON PRESSED FOR (Supervisor ui src/sign-in/main.ts `signIn`,
// once-more.ts `pressedLogIn`): where it asks for the passkey by itself nobody chose anything, and the vault's own
// page asks what it asks. So the press has to say that it is one. A first screen whose "Log in" did not say it would
// leave the person who has just chosen with "Let <app> use <account>?": this line is red then, at "ASKED".
// HELD HERE, IN A STEP OF ITS OWN AND THE WALK'S LAST: the step in which the log-in is made is about the round that
// follows it, and a step that fails ends the walk, so a failure of this line costs no other line its judgement. (And
// what the log-in met is told in that step's line, where that step ends: a walk that ends between the two has said it.)
// TOLD, NOT HELD: the road, visit by visit, and how often the node was asked to keep a note that an account was
// chosen for an app, and to give one up.
await step(g2, `A LOG-IN A PERSON PRESSED FOR, INTO AN APP THAT IS NOT THE DOCK: in a browser new to ${G}, whose device has ${G}'s passkey, ${G}'s name was typed on the sign-in page's first screen and "Log in" pressed, on the way into ${wallet} at its own address (the other device of the step "ITS KEY WENT", where that was done): the vault's own page SHOWS that ${wallet} can now use ${G}, once, and ASKS nothing`, async () => {
    const { grants } = typedLogIn;
    check(
        grants.length === 1 && grants[0].kind === "shown" && grants[0].title === `${wallet}.${rootName} can now use ${G}`,
        `${typedLogInMet()}, where it shows "${wallet}.${rootName} can now use ${G}", once, and asks nothing: the person pressed for this log-in (${typedLogInRoad()})`,
    );
    return `it showed that, once, and asked nothing. TOLD, NOT HELD: ${typedLogInRoad()}`;
});

// (With PLANTS=1: the wrong-expectation lines, and a run in which one of them was not reached or not red fails.)
const wrongLines = wrongEnd();
await done(`accounts: ${A}, ${B}, ${C1}, ${C2}, ${D}, ${E}, ${F}, ${G}, ${H}${noOutside ? `\nNOT WALKED: the message posted by a window of another site: ${noOutside}` : ""}${notReached.map((said) => `\nNOT REACHED: ${said}`).join("")}${wrongLines.lines}`);
if (!wrongLines.well) process.exit(1);
