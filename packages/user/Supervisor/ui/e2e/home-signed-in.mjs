// Someone signed in on this browser, and an app that sends them straight back
// to the sign-in page (gofractally/psibase#2326, gofractally/psibase#3237).
// In Chromium with a virtual passkey, where a frame sees its own origin's
// storage (Chrome's rule), against a running node with the wallet installed.
// The account is made as every account is: by the sign-up service's page and
// an invite (signin-lib.mjs, signup-steps.mjs).
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=<the chain's CA> node home-signed-in.mjs <port> [name]
//
// THE ACCOUNT'S NAME IS DRAWN OF THE READABLE KIND, ON PURPOSE (Tokens ui/e2e/
// names.mjs `readableName`, which asks the tree's own account coder). The walk
// holds a session's subject, and what a page says, against the name's text;
// of an account whose name is stored hashed the node's answer is `#` and
// thirteen characters, never the name. That the sign-in walks hold for a
// hashed name too is gofractally/psibase#3248, not this walk: a name given as
// [name] has to be a readable one, and the first step says which kind it is.
//
// (What this walk no longer holds: that the network's front page, `www`, is
// entered as the account that is signed in, and stays public where it cannot
// be. `www` is one static page now, the same for everyone, and keeps no
// session to enter (Www ui/src/main.ts); what it shows someone signed in is
// walked by its own landing.mjs.)
//
// The rules it holds the pages to:
//   - AN APP THAT SENDS THE VISITOR STRAIGHT BACK does not cost them their
//     sign-in. Where the page has tried once more and the visitor is here
//     again, it says so and asks for no passkey; and "TRY AGAIN" IS THE
//     PERSON'S OWN WORD: it ends the app's session and makes its login anew.
//     With a key of the account kept, no passkey is asked for;
//   - THE VAULT KEEPS NO KEY, and the tab is at the sign-in page again a
//     moment after it left for the wallet: NOTHING IS ENDED AND NOTHING IS
//     ASKED. An address is not the person's word, and a login cannot be made
//     anew here without the passkey: the wallet is entered with the session
//     it had;
//   - THE TRUE BOUNCE WITH NO KEY: the node no longer takes the wallet's
//     login (the walk gives that token up at the node, as a log-out elsewhere
//     does; no page is changed for it), and the wallet sends the visitor
//     back. The page stops at its screen, which does NOT say that the passkey
//     is not needed; ONE press of "Try again", the passkey once, and the
//     wallet is entered with a login made now.
//
// WHAT IS LEFT (gofractally/psibase#3237): "a key is kept" is not "a new login
// is in hand". Where a key is kept and the login made anew fails all the same,
// the app's session is ended and none is made, as before. Not walked here.
//
// FAULTS IT IS HELD AGAINST, each planted in the Supervisor's sign-in page,
// built and installed in place of the tree's (the step that fails, and what
// it says):
//   once-more.ts `onceMore`, the code as it was (a login made anew whether or
//     not a key is kept): THE VAULT KEEPS NO KEY fails, the passkey asked for
//     once and the wallet's session another than it held.
//   main.ts `start`, the page's mark of its one try not set where the visit
//     goes on with the session the app has: THE VAULT KEEPS NO KEY fails, no
//     mark kept.
//   main.ts `start`, the app's session ended where the page stops at its
//     screen: the "Try again" step fails at the screen, the wallet's session
//     gone before anybody pressed.
//   main.ts `showRefused`, "Try again" as it was (the marks forgotten, the
//     page loaded again): the "Try again" step fails, the wallet's host
//     holding the session it held before the press.
//   once-more.ts `refusedWords`, the passkey sentence whatever is kept: THE
//     TRUE BOUNCE fails, the screen saying that the passkey is not needed.
//   main.ts `loginAnew`, the passkey not asked for where the login cannot be
//     signed for want of the key: THE TRUE BOUNCE fails, the page at its
//     screen again after the press, the passkey asked for no time, the
//     wallet's host taking the browser for nobody.
//
// Every step prints "ok" or "FAIL"; the first failure ends the run.
import { kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import { S, SIGN_IN, T, check, done, person, prompts, root, sessionSub, signUp, step, visible, wallet, welcome } from "./signin-lib.mjs";

const A = process.argv[3] ?? readableName("ha7");
const p = await person("a", true);

/** How often the passkey was asked for since the step began (or since `p.log` was last emptied). */
const asked = () => prompts(p).get + prompts(p).create;
/** What the screen says, as a person reads it. */
const words = (text) => text.replace(/\s+/g, " ").trim();
/** The session `host`'s cookie holds: HELD BY THE WALK TO BE COMPARED, NEVER SAID; "": none. */
const sessionOf = async (host) => (await p.context.cookies(`${S}://${host}.${root}/`)).find((c) => c.name === "__Host-SESSION")?.value ?? "";
/** Who `host` takes this browser for, asked of the node in a file of that host that runs no script: "" where nobody. */
const takenFor = async (host) => {
    const tab = await p.context.newPage();
    try {
        await tab.goto(`${S}://${host}.${root}/common/whoami`);
        return (await tab.evaluate(async () => (await (await fetch("/common/whoami", { cache: "no-store" })).json()).account)) ?? "";
    } finally {
        await tab.close();
    }
};
const hasSession = () => p.page.evaluate(() => !!localStorage.getItem("psibase.guest-session.v1"));

/** Waits until the browser rests on a page of `host` that is not the sign-in page. */
const lands = async (host, what) => {
    const page = p.page;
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
            if (await visible(page, `#view-${view}:not([hidden])`))
                throw new Error(`${what}: the sign-in page stopped at its "${view}" screen`);
        }
        if (Date.now() > end) throw new Error(`${what}: did not reach ${host}.${root}`);
        await page.waitForTimeout(200);
    }
};
/** The sign-in page's mark `name` for the wallet, in this tab (a time; 0: none): read in a file of its host that runs no script. */
const markOf = async (name) => {
    await p.page.goto(`${S}://supervisor.${root}/common/whoami`);
    return p.page.evaluate((key) => Number(sessionStorage.getItem(key) ?? 0), `psibase.sign-in.${name}.${wallet}`);
};
/** The vault's own storage is left with no key of any account: how many were there. */
const keysOutOfTheVault = async () => {
    const tab = await p.context.newPage();
    try {
        await tab.goto(`${S}://vault.${root}/frame.html`);
        return await tab.evaluate(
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
    } finally {
        await tab.close();
    }
};

await step(p, `${A} signs up on the way to the wallet`, async (page) => {
    await page.goto(`${S}://${wallet}.${root}/`);
    await welcome(page);
    // A first account: the sign-up service's page, the invite's page where the name is chosen, its passkey.
    await signUp(p, A, { host: `${wallet}.${root}` });
    check((await sessionSub(p, wallet)) === A, `the wallet's session is ${await sessionSub(p, wallet)} (${kindOf(A)})`);
    return kindOf(A);
});

await step(p, 'an app that sends the visitor straight back does not cost them the sign-in, and "Try again" makes the app\'s login anew: with a key kept, no passkey', async (page) => {
    // As the sign-in page finds things when an app refused the session it
    // was just given, twice: the marks it leaves on the way out are set by
    // hand, since no app here refuses.
    await page.goto(`${SIGN_IN}?step=manage&app=${wallet}&path=/`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await page.evaluate((app) => {
        sessionStorage.setItem(`psibase.sign-in.returned.${app}`, String(Date.now()));
        sessionStorage.setItem(`psibase.sign-in.retried.${app}`, String(Date.now()));
    }, wallet);
    const held = await sessionOf(wallet);
    check(held, "the wallet's host holds no session before the visitor is sent back");
    p.log.length = 0;
    await page.goto(`${SIGN_IN}?app=${wallet}&path=/`);
    await page.waitForSelector("#view-refused:not([hidden])", { timeout: T });
    const said = words(await page.locator("#view-refused").innerText());
    check(said.includes(`signed in as ${A}`), `it said: ${said}`);
    check(await hasSession(), "the browser's sign-in was thrown away");
    check(asked() === 0, `the passkey was asked for ${asked()} times`);
    check((await sessionOf(wallet)) === held, "THE PAGE ENDED THE WALLET'S SESSION BY ITSELF, at its screen: the wallet's host no longer holds the session it held");
    await page.click("#btn-refused-retry");
    await lands(wallet, "trying again");
    check(asked() === 0, `trying again asked for the passkey ${asked()} times`);
    check((await sessionSub(p, wallet)) === A, `the wallet's session is ${await sessionSub(p, wallet)}`);
    // (The person's own press: the session the wallet's host held is ended and a login made now. The one kept may be one the node no longer takes.)
    check((await sessionOf(wallet)) !== held, `"TRY AGAIN" MADE NO LOGIN ANEW: the wallet's host holds the session it held before the press`);
    return `${said.slice(0, 140)}; "Try again": the wallet entered as ${A} with a login made now, no passkey`;
});

await step(p, "THE VAULT KEEPS NO KEY FOR THE ACCOUNT, and the tab is at the sign-in page again a moment after it left for the wallet (an address, nobody's press): nothing is ended and nothing is asked; the wallet is entered with the session it had", async (page) => {
    // As on a browser that was signed in before the vault kept the
    // account's key, or whose vault lost it.
    const removed = await keysOutOfTheVault();
    check(removed >= 1, "the vault kept no key to remove");
    const held = await sessionOf(wallet);
    check(held, "the wallet's host holds no session");
    p.log.length = 0;
    const began = Date.now();
    await page.goto(`${SIGN_IN}?app=${wallet}&path=/`);
    await lands(wallet, "at the sign-in page again, with no key in the vault");
    // WHAT THE STEP HOLDS, each thing said where it does not hold: one does not hide another.
    const wrong = [];
    if (asked() !== 0) wrong.push(`THE PASSKEY WAS ASKED FOR ${asked()} TIME(S), at an address nobody pressed at`);
    if ((await sessionSub(p, wallet)) !== A) wrong.push(`the wallet's session is ${await sessionSub(p, wallet)}`);
    if ((await sessionOf(wallet)) !== held) wrong.push("THE WALLET'S HOST HOLDS ANOTHER SESSION THAN IT HELD: the one it held was ended, by an address nobody pressed at");
    // (That the page took the visit for one the wallet sent straight back: its own mark of the try it makes then,
    // which is also what stops a visitor who is truly sent back, the next time. Without it this step showed nothing.)
    const taken = await markOf("retried");
    if (taken < began)
        wrong.push(`THE SIGN-IN PAGE KEEPS NO MARK OF THE TRY IT MAKES for a visitor the wallet sent straight back (${taken ? "the one it keeps is older than this visit" : "none"}): either the visit came too late, and this step showed nothing of what the page ends then, or the page no longer notes the try, and a visitor who is truly sent back would never be stopped`);
    check(wrong.length === 0, wrong.join(". "));
    return `${removed} key(s) removed; the page took the visitor for one the wallet sent straight back, ended nothing and asked nothing; in as ${A}, with the session the wallet had`;
});

await step(p, 'THE TRUE BOUNCE WITH NO KEY: the node no longer takes the wallet\'s login and the vault keeps no key. The wallet sends the visitor back, and the page stops at its screen, which does not say that the passkey is not needed; ONE press of "Try again", the passkey once, the wallet entered with a login made now', async (page) => {
    const dead = await sessionOf(wallet);
    check(dead, "the wallet's host holds no session to give up");
    // THE WALLET'S LOGIN IS GIVEN UP AT THE NODE, as host:auth does it when an account logs out (the token is its own
    // authority for that): the browser still holds it in the wallet's cookie, and the sign-in pages' plugins still
    // keep it as the wallet's login. In a file of the sign-in pages' host that runs no script. Never said.
    const tab = await p.context.newPage();
    let status;
    try {
        await tab.goto(`${S}://supervisor.${root}/common/whoami`);
        status = await tab.evaluate(async ([to, token]) => (await fetch(to, { method: "POST", headers: { Authorization: `Bearer ${token}` } })).status, [`${S}://transact.${root}/logout`, dead]);
    } finally {
        await tab.close();
    }
    check(status >= 200 && status < 300, `the node answered ${status} when the wallet's login was given up`);
    const still = await takenFor(wallet);
    check(!still, `THE STATE WAS NOT MADE: the wallet's host still takes the browser for ${still} after its login was given up at the node`);
    p.log.length = 0;
    p.visited.length = 0;
    await page.goto(`${S}://${wallet}.${root}/`);
    await page.waitForSelector("#view-refused:not([hidden])", { timeout: 3 * T });
    const visits = p.visited.filter((u) => u.startsWith(`${SIGN_IN}?`)).length;
    const said = words(await page.locator("#view-refused").innerText());
    check(!/passkey is not needed/i.test(said), `THE SCREEN SAYS THAT THE PASSKEY IS NOT NEEDED, where no key is kept and "Try again" asks for it: ${said}`);
    // ONE PRESS. Then, until the tab rests: at the wallet, with another session than the one given up; or at the
    // page's screen again (the page shows its first screen while the passkey is asked for; the screen it stopped
    // at, shown again after the load the press makes, is a stop).
    const from = p.visited.length;
    await page.click("#btn-refused-retry");
    const end = Date.now() + 2 * T;
    let again = "";
    for (;;) {
        const at = new URL(page.url());
        if (at.host === `${wallet}.${root}` && (await sessionOf(wallet)) !== dead) break;
        if (p.visited.length > from && (await visible(page, "#view-refused:not([hidden])"))) {
            again = words(await page.locator("#view-refused").innerText());
            break;
        }
        if (Date.now() > end) throw new Error(`after "Try again" the tab came neither to the wallet nor to the page's screen: it is at ${at.host}${at.pathname}; the passkey was asked for ${asked()} time(s)`);
        await page.waitForTimeout(200);
    }
    if (!again) await lands(wallet, 'after "Try again"');
    // WHAT THE PRESS DOES, each thing said where it does not hold: one does not hide another. (The passkey: counted
    // from before the wallet was opened, so one asked for before anybody pressed is counted too.)
    const whose = await takenFor(wallet);
    const wrong = [];
    if (again) wrong.push(`"TRY AGAIN" DID NOT ENTER THE WALLET: the page stopped at its screen again ("${again.slice(0, 140)}")`);
    if (asked() !== 1) wrong.push(`THE PASSKEY WAS ASKED FOR ${asked()} TIME(S), not once`);
    if (whose !== A) wrong.push(`the wallet's host takes the browser for ${whose || "nobody"} after "Try again"`);
    check(wrong.length === 0, wrong.join(". "));
    return `the node answered ${status} to the login given up; the wallet sent the visitor back and the tab came to the sign-in page ${visits} time(s) before it stopped: "${said.slice(0, 120)}"; one press of "Try again", the passkey once, in as ${A} with a login made now`;
});

await done();
