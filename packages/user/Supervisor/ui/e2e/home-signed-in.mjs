// Someone signed in on this browser, and an app that sends them straight back
// to the sign-in page (gofractally/psibase#2326). In Chromium with a virtual
// passkey, where a frame sees its own origin's storage (Chrome's rule),
// against a running node with the wallet installed. The account is made as
// every account is: by the sign-up service's page and an invite
// (signin-lib.mjs, signup-steps.mjs).
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=<the chain's CA> node home-signed-in.mjs <port> [name]
//
// (What this walk no longer holds: that the network's front page, `www`, is
// entered as the account that is signed in, and stays public where it cannot
// be. `www` is one static page now, the same for everyone, and keeps no
// session to enter (Www ui/src/main.ts); what it shows someone signed in is
// walked by its own landing.mjs.)
//
// The rules it holds the pages to:
//   - an app that sends the visitor straight back does not cost them their
//     sign-in: the page says so and asks for no passkey, and trying again
//     works;
//   - signed in on a browser whose vault has no key for the account, and at
//     the sign-in page again a moment after leaving for the wallet: the
//     passkey is asked for, once, and the wallet is entered, not refused.
//
// Every step prints "ok" or "FAIL"; the first failure ends the run.
import { S, SIGN_IN, T, check, done, person, prompts, rand, root, sessionSub, signUp, step, visible, wallet, welcome } from "./signin-lib.mjs";

const A = process.argv[3] ?? `ha${rand()}1`;
const p = await person("a", true);

/** How often the passkey was asked for since the step began (or since `p.log` was last emptied). */
const asked = () => prompts(p).get + prompts(p).create;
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
    // (The wallet's host may hold another session for a moment after the tab is there, until the supervisor's frame
    // in the wallet has made the account's login: waited for, and said where it was not there at once.)
    const first = await sessionSub(p, wallet);
    const from = Date.now();
    while ((await sessionSub(p, wallet)) !== A) {
        if (Date.now() - from > T) throw new Error(`the wallet's session is ${await sessionSub(p, wallet)}`);
        await page.waitForTimeout(100);
    }
    return first === A ? "" : `the wallet's host held another session at first (${first ?? "none"}), and ${A}'s ${Date.now() - from} ms later`;
});

await step(p, "an app that sends the visitor straight back does not cost them the sign-in", async (page) => {
    // As the sign-in page finds things when an app refused the session it
    // was just given, twice: the marks it leaves on the way out are set by
    // hand, since no app here refuses.
    await page.goto(`${SIGN_IN}?step=manage&app=${wallet}&path=/`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await page.evaluate((app) => {
        sessionStorage.setItem(`psibase.sign-in.returned.${app}`, String(Date.now()));
        sessionStorage.setItem(`psibase.sign-in.retried.${app}`, String(Date.now()));
    }, wallet);
    p.log.length = 0;
    await page.goto(`${SIGN_IN}?app=${wallet}&path=/`);
    await page.waitForSelector("#view-refused:not([hidden])", { timeout: T });
    const said = (await page.locator("#view-refused").innerText()).replace(/\s+/g, " ");
    check(said.includes(`signed in as ${A}`), `it said: ${said}`);
    check(await hasSession(), "the browser's sign-in was thrown away");
    check(asked() === 0, `the passkey was asked for ${asked()} times`);
    await page.click("#btn-refused-retry");
    await lands(wallet, "trying again");
    check(asked() === 0, `trying again asked for the passkey ${asked()} times`);
    check((await sessionSub(p, wallet)) === A, `the wallet's session is ${await sessionSub(p, wallet)}`);
    return said.slice(0, 120);
});

await step(p, "signed in on a browser whose vault has no key for the account: the passkey is asked for and the app is entered, not refused", async (page) => {
    // As on a browser that was signed in before the vault kept the
    // account's key, or whose vault lost it.
    const removed = await keysOutOfTheVault();
    check(removed >= 1, "the vault kept no key to remove");
    p.log.length = 0;
    await page.goto(`${SIGN_IN}?app=${wallet}&path=/`);
    await lands(wallet, "signing in with no key in the vault");
    check(asked() === 1, `the passkey was asked for ${asked()} times`);
    check((await sessionSub(p, wallet)) === A, `the wallet's session is ${await sessionSub(p, wallet)}`);
    return `${removed} key(s) removed; one passkey prompt; in as ${A}`;
});

await done();
