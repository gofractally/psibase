// The account flow end to end: sign up, log out, log in, another account,
// switch, and the same with a passkey that gives no secret (a password).
// In Chromium with virtual passkeys, against a running node whose sign-up
// service uses either the development provider or a stand-in provider with
// a page (#login, #approve). With signin-lib.mjs beside it: the visitor, the
// steps and the way through a sign-up are the library's. (And names.mjs and
// storage-keys.ts, each as a link to the tree's, where this is run from a flat
// copy: see where each is imported below.)
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem APP=profiles \
//   node sign-in-flow.mjs <port> [nameA] [nameB] [nameC]
//
// The rules it holds the page to:
//   - an account has a passkey of its own, named after it, which says which
//     account and chain it is for;
//   - a first account is signed up for with a sign-in provider: the
//     provider, then the invite the sign-up service made, on the invite's
//     own page, where the username is chosen, then its passkey in the
//     vault's window (and its password, for a passkey that gives no
//     secret), in: Home, and on to the app (gofractally/psibase#2532);
//   - the first screen logs in: a name that is not an account is said to
//     be none, and is not turned into a sign-up;
//   - a further account is made as a first one is, through the sign-in
//     provider, from the accounts' own button, and gets a passkey of its
//     own; the sign-in page makes no account from one the visitor has;
//   - a passkey is only ever asked for on the vault's host;
//   - signing in is a name and one passkey prompt, with no account chooser
//     and no password field for a passkey that needs none;
//   - a passkey picked for the wrong name is named, and nothing is signed in;
//   - the only test of a passkey is the chain: when the chain cannot be asked,
//     nobody is signed in, whatever this browser remembers;
//   - a passkey is made last, for a name that is free at that moment: a
//     name taken while its owner was choosing costs no passkey, and one
//     taken in the instant after is said to be, with what became of the
//     passkey made for it;
//   - no passkey is made for a name whose account this browser already
//     holds: the vault's window, opened for a name the invitation's page
//     found free before the account was made here, makes none and goes,
//     and the invitation's page says so and asks for another name;
//   - a passkey is thrown away only when the chain says it opens nothing: a
//     name that is "taken" may be the visitor's own account, made from a
//     page that was cut off, and then the passkey signs them in to it;
//   - a passkey that was made for a name and does not open the account of
//     that name is said to be that, and removed, so that two passkeys with
//     one label can be told apart;
//   - after signing out the browser knows nothing of who was here;
//   - after "Sign out" in Home's menu nobody gets back in as the account by a
//     key the sign-out left in this browser: that holds for an account that
//     was brought here by its key too (gofractally/psibase#3409: the last
//     step but one); and such an account's way back in is its key file: its
//     row on the sign-in page says so, and opens the form for one.
//
// Every step prints "ok" or "FAIL"; the first failure ends the run. No check of this walk is open (open-lines.mjs).
import {
    NAME_FORM, PROVIDER, S, SIGN_IN, T, acctNotice, app, browser, buttonSays, carryOn, chainId, check, equip, goesOnIn, logHoldsSecret, nameHint, noSecretOn, notice, openEnd, openVault, passkeys, people, person, promptedAt, prompts,
    rand, record, remembered, results, root, secretOn, secretRead, sessionSub, shots, signUp, signUpKept, snap, spelled, step, toFirstScreen, toFirstScreenOrStep, toNameScreen, vaultKeys, visible, wallet, welcome,
} from "./signin-lib.mjs";

// (The first argument, the port of the chain under test, is the library's; so are the visitor, the steps, and the
// way through a sign-up: the sign-up service's first page, its provider, the invite's own page where the name is
// chosen, the vault's window where the passkey is made, Home, and on to the app. gofractally/psibase#2532.)
// EACH ACCOUNT'S NAME IS DRAWN OF THE READABLE KIND (Tokens ui/e2e/names.mjs, which asks the tree's own account
// coder; gofractally/psibase#2608). The library holds a session's subject against the name's text (`sessionSub`),
// and of a name that is stored hashed the subject is `#` and thirteen characters, never the name: of names drawn at
// random about one in four is such a name. In the tree the coder is taken from where it is; run from a flat copy,
// names.mjs is beside this script AS A LINK to the tree's file (not a copy: it reads the tree's coder).
/**
 * THE FILE BESIDE THE SCRIPT IS TAKEN ONLY WHERE THE TREE'S IS NOT THERE (the import's own code for a module that is
 * not found): any other failure of the first import is thrown as it came. With every failure taken for that code, a
 * file that is there and could not be read as a module was reported as a file missing beside the script.
 * (A file that names.mjs imports itself, where not found, gives that same code: the one beside is tried then too.
 * storage-keys.ts, the other file taken so below, imports nothing.)
 */
const notThere = (e) => {
    if (e?.code !== "ERR_MODULE_NOT_FOUND") throw e;
};
const { readableName } = await import("../../../Tokens/ui/e2e/names.mjs").catch((e) => (notThere(e), import("./names.mjs")));
const A = process.argv[3] ?? readableName("fa1");
const B = process.argv[4] ?? readableName("fb1");
const C = process.argv[5] ?? readableName("fc1");
// A SIGN-UP ENDS IN ANOTHER WINDOW: the vault's, which goes on to Home. The visitor's page is `p.page` afterwards,
// not the page the step began with. And a passkey opens its account only in the window it was made in (signin-lib.mjs
// `openVault`): the order of the steps below keeps every later log-in in that window.
/** The request by which the invite's page creates the account: the creating transaction, sent from that page. */
const CREATION = (u) => u.host === `invite.${root}` && u.pathname === "/proxy/transact/push_transaction";
// (In the Safari storage mode too an account's first entry into the app takes no passkey, for an account chosen for
// the app a moment after it was made and at the end of a sign-up that goes on to the app: the vault's own page hands
// its frame under the sign-in pages the account's signing key, gofractally/psibase#3252. No check is open for it.)
// (NO CHECK IS OPEN. The one that was, `key-left-by-sign-out-in-home-gets-into-the-wallet` for gofractally/psibase#3409,
// is a plain hold of the step "BROUGHT TO A SECOND BROWSER BY ITS KEY", below: the vault keeps a key that is brought in
// at the sign-in page under the name of the account it is for, and "Sign out" in Home's menu takes it.)
const until = async (what, fn, ms = T) => {
    for (const end = Date.now() + ms; ; ) {
        const got = await fn();
        if (got) return got;
        if (Date.now() > end) throw new Error("timed out: " + what);
        await new Promise((done) => setTimeout(done, 300));
    }
};
/** What the invite's page says went wrong, beside its name field. */
const inviteAlert = async (page) => ((await page.locator(`${NAME_FORM} [role="alert"]`).innerText().catch(() => "")) ?? "").trim();
// THE WRONG-EXPECTATION LINES (PLANTS=1), in the form manage-keys.mjs has them (its `hold`). The steps "a name this
// browser already holds an account of" and "brought to a second browser by its key", below, make their holds by
// `hold`: each with what was READ, what is held, and a wrong expectation of its own. PLANTS=1 holds the wrong one too,
// in the same comparison at the same line, which must then turn red; the walk says so of each and goes on, and ends
// well only if every one of them turned its line red.
// WHAT THAT SHOWS, AND WHAT NOT. With the one comparison (`same`) a line that held what is right is red for every
// other expectation BY CONSTRUCTION. So such a run shows which hold lines the run REACHED and what was read at each.
// It does NOT show that a fault of the pages would be seen at these lines: that is with the pages' own unit tests.
const PLANTS = process.env.PLANTS === "1";
/** Each wrong expectation that was held: its line, in words, and whether it turned red. */
const wrong = [];
/**
 * THE HOLD LINES A WHOLE WALK MAKES, with PLANTS and without: another number at the walk's end is a line that holds
 * something and was NOT REACHED, or one made twice, and the walk fails there, saying both numbers.
 * THE NUMBER: the nine `hold` lines of the step "a name this browser already holds an account of", and the fourteen of
 * the step "brought to a second browser by its key". Six up to the sign-out: each browser's page shows the key no
 * more, and each browser's log holds it nowhere; Home's host has nobody's session after the sign-out; the tab does not
 * end in the wallet as the account. Eight of the way back in: the account's row on the sign-in page; the form its
 * press opens; that the press asked for no passkey; the page and the log once more, after the key was pasted a second
 * time; the wallet's session; the row on a sign-in page started anew; the wallet's own address once more.
 */
const HOLDS_WHOLE = 23;
let holdsMade = 0;
/** What was read is what is expected: the same when written out (a list in its order, a record in the order of its names). */
const same = (found, expected) => JSON.stringify(found) === JSON.stringify(expected);
/**
 * HELD: `found`, what was read, is what is `wanted`, or the step fails here, saying both (`what`: of what, in words).
 * `fault` is the wrong expectation of this line (above).
 */
const hold = (what, found, wanted, fault) => {
    if (!same(found, wanted)) throw new Error(`${what}: found ${JSON.stringify(found)}, where ${JSON.stringify(wanted)} is held`);
    holdsMade += 1;
    if (!PLANTS) return;
    const red = !same(found, fault);
    wrong.push({ what, red });
    console.log(`     WRONG EXPECTATION, ${what}: ${JSON.stringify(fault)} held in place of ${JSON.stringify(wanted)}: ${red ? "RED at this line, as it must be" : "NOT RED: THIS LINE HOLDS NOTHING"}`);
};
/** The sign-up service's provider on this chain: the development one has no page, and gives every sign-up an identity of its own. */
const DEV_PROVIDER = await (async () => {
    const reply = await fetch(`${S}://x-signup.${root}/status`).catch(() => undefined);
    const status = reply?.ok ? await reply.json() : {};
    return (status.providers ?? []).every((p) => p.name === "dev");
})();

// THE DATABASE OF THE CLIENT PLUGINS' TABLES, ITS VERSION AND ITS ONE STORE, as the host names them: the host's own
// constants (src/host/storage-keys.ts, which imports nothing), handed into the page as values. In the tree the file is
// taken from where it is; run from a flat copy, storage-keys.ts is beside this script AS A LINK to the tree's file, as
// names.mjs is (and taken only where the tree's is not there: `notThere`).
const { HOST_TABLES_DB, HOST_TABLES_VERSION, HOST_TABLES_ROWS } = await import("../src/host/storage-keys.ts").catch((e) => (notThere(e), import("./storage-keys.ts")));

const signOutEverywhere = async (p) => {
    await p.page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/`);
    await p.page.waitForSelector("#btn-forget:not([hidden])", { timeout: T });
    // What the host of client plugins keeps on this device, filed under the account's name
    // (src/host/storage-keys.ts), and the record an earlier form of it kept: put there here,
    // so that every sign-out in this script shows what signing out does with each. SIGNING OUT
    // REMOVES KEYS, NOT DATA: the old record of who was signed in goes (`forgetHostSession`), and
    // what the apps saved on the device, the client plugins' tables, is LEFT, with the row in it
    // (erasing it is the person's own act: "Erase what this browser kept" in Home's settings).
    await p.page.evaluate(([tables, version, rows]) => new Promise((resolve, reject) => {
        localStorage.setItem("psibase.client-host.identity.v1", JSON.stringify({ wallet: { user: "somebody", token: "t" } }));
        // (THE STEP IS A COPY of the host's, `upgradeHostTables` (the store made where it lacks, emptied below version
        // 2): it runs inside the page, where only text and values reach. The row is as the host keeps one: [chain id,
        // user, app, table, the key's bytes] and the row's bytes.)
        const open = indexedDB.open(tables, version);
        open.onupgradeneeded = (event) => (!open.result.objectStoreNames.contains(rows) ? open.result.createObjectStore(rows) : event.oldVersion < 2 ? open.transaction.objectStore(rows).clear() : undefined);
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
            const db = open.result;
            const tx = db.transaction(rows, "readwrite");
            tx.objectStore(rows).put(new Uint8Array([1]), ["chain", "somebody", "wallet", "watched", new Uint8Array([0x6b]).buffer]);
            tx.oncomplete = () => { db.close(); resolve(); };
            tx.onerror = () => reject(tx.error);
        };
    }), [HOST_TABLES_DB, HOST_TABLES_VERSION, HOST_TABLES_ROWS]);
    await p.page.click("#btn-forget");
    await welcome(p.page);
    const left = await p.page.evaluate(async ([tables, version, rows]) => {
        const kept = (await indexedDB.databases()).map((d) => d.name);
        // (The row put there above, read back: the database is there, and so is what was in it.)
        const row = !kept.includes(tables)
            ? undefined
            : await new Promise((resolve, reject) => {
                  const open = indexedDB.open(tables, version);
                  // (THE STEP, A COPY as above: every opener of the database runs it, also one that expects to find the database made.)
                  open.onupgradeneeded = (event) => (!open.result.objectStoreNames.contains(rows) ? open.result.createObjectStore(rows) : event.oldVersion < 2 ? open.transaction.objectStore(rows).clear() : undefined);
                  open.onerror = () => reject(open.error);
                  open.onsuccess = () => {
                      const db = open.result;
                      const got = db.transaction(rows, "readonly").objectStore(rows).get(["chain", "somebody", "wallet", "watched", new Uint8Array([0x6b]).buffer]);
                      got.onsuccess = () => (db.close(), resolve(got.result ? Array.from(got.result) : null));
                      got.onerror = () => (db.close(), reject(got.error));
                  };
              });
        return { item: localStorage.getItem("psibase.client-host.identity.v1"), kept, row };
    }, [HOST_TABLES_DB, HOST_TABLES_VERSION, HOST_TABLES_ROWS]);
    check(left.item === null, "signing out left the client-plugin host's old record of who was signed in");
    check(left.kept.includes(HOST_TABLES_DB) && JSON.stringify(left.row) === "[1]", `signing out removed what the apps saved on this device: the databases left are ${left.kept.join(", ")}; the row reads ${JSON.stringify(left.row)}`);
};

// ====================================================== with a secret (PRF)

const a = await person("A", true);
const chain = await chainId(a);
const says = (name) => `${name}@${chain.slice(0, 32)}`;

await step(a, `${A} signs up: the provider first, then the invite's own page, where the name is chosen, then one new passkey in the vault's window, in; nothing is left of the sign-up's own session`, async (page) => {
    await toFirstScreen(page);
    check((await page.locator('#start-form input[type="password"]').count()) === 0, "the first screen has a password field");
    check((await page.inputValue("#start-name")) === "", "a name is filled in for a stranger");
    await buttonSays(page, "Log in");
    await page.waitForSelector(PROVIDER, { timeout: T });
    const offered = (await page.locator("#start-providers button").allInnerTexts()).map((t) => t.trim());
    check(offered.length >= 1 && offered.every((t) => t.length > 0), `the providers offered: ${JSON.stringify(offered)}`);
    await snap(a, "first-screen");
    // The provider is asked before any passkey exists.
    await page.click(PROVIDER);
    // The sign-up service's own first page, on its own host: no passkey yet.
    await page.waitForSelector("#providers button", { timeout: T });
    check(new URL(page.url()).host === `x-signup.${root}`, `the ways to sign up are shown at ${page.url()}`);
    check(prompts(a).create === 0 && prompts(a).get === 0, `a passkey was asked for before the provider: ${JSON.stringify(prompts(a))}`);
    check((await passkeys(a)).length === 0, "a passkey exists before the provider was asked");
    a.handle = A;
    const did = await carryOn(a, A);
    // (The visitor's page is the vault's window from here: it went on to Home, and then to the app, which asked
    // which account it is to see.)
    page = a.page;
    check(did.filter((d) => d !== "provider-page").join() === "how,name,to-app,continue", `the visitor had to: ${did.join(", ")}`);
    // The name is chosen on the invite's own page; its button makes the passkey. A HOST'S invite (the sign-up service
    // made this one) welcomes the visitor to the network and names no account (Invite/ui/src/rows.ts, `headOf`).
    check(/^Welcome to \S/.test(a.nameForm.said) && !a.nameForm.said.includes("@"), `the invite's page said "${a.nameForm.said}"`);
    check(a.nameForm.button === "Create passkey", `the button said "${a.nameForm.button}"`);
    const made = prompts(a);
    check(made.create === 1, `${made.create} passkeys were created`);
    check(made.get <= 1, `the passkey was asked for ${made.get} more times`);
    check(!did.includes("keep-password"), "a password was shown for a passkey that needs none");
    const keys = await passkeys(a);
    check(keys.length === 1, `the device has ${keys.length} passkeys`);
    check(keys[0].says === says(A), `the passkey says "${keys[0].says}", not "${says(A)}"`);
    check((await sessionSub(a)) === A, `the app's session is ${await sessionSub(a)}`);
    const r = await record(a, A);
    check(r?.state === "normal", `the account is ${r?.state}`);
    // The session the sign-up made for itself is gone; the browser's
    // session is the passkey's.
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    check((await signUpKept(a)) === null, `the sign-up's own session is still kept: ${await signUpKept(a)}`);
    const left = await remembered(a);
    check(left.session && left.passkey, `after signing up the browser has ${JSON.stringify(left)}`);
    return `prompts: ${JSON.stringify(made)}; did: ${did.join(", ")}; the invite's page proposed "${a.nameForm.proposed}" for a name; passkey says ${keys[0].says}`;
});

await step(a, "signing out of this browser leaves nothing of who was here", async (page) => {
    await signOutEverywhere(a);
    const left = await remembered(a);
    check(left.accounts === null && !left.session && !left.passkey, `left behind: ${JSON.stringify(left)}`);
    check((await sessionSub(a)) === undefined, `the app still has a session for ${await sessionSub(a)}`);
    check((await page.inputValue("#start-name")) === "", "the name is still filled in");
    check((await signUpKept(a)) === null, "a sign-up's session is kept");
    return "no accounts, no session, no passkey hint, no cookie, no sign-up session";
});

await step(a, `${A} logs in: the name and one passkey prompt, no chooser, no password field`, async (page) => {
    await toFirstScreen(page);
    check((await page.locator('#start-form input[type="password"]').count()) === 0, "the first screen has a password field");
    await page.fill("#start-name", A);
    await buttonSays(page, "Log in");
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    const did = await carryOn(a, A);
    const made = prompts(a);
    check(made.create === 0 && made.get === 1, `prompts: ${JSON.stringify(made)}`);
    check(did.length === 0, `the visitor had to: ${did.join(", ")}`);
    check(!a.visited.some((u) => u.includes("step=account")), "the account step was shown");
    check((await sessionSub(a)) === A, `the app's session is ${await sessionSub(a)}`);
    return `prompts: ${JSON.stringify(made)}`;
});

// (Before any other account is made on this device: see the note on windows at the top.)
await step(a, `the session lapses: ${A}'s name is offered and its passkey, and no other, is asked for`, async (page) => {
    // The session ends without a sign-out: the browser still knows the account.
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await page.evaluate(() => localStorage.removeItem("psibase.guest-session.v1"));
    await a.context.clearCookies();
    await toFirstScreen(page);
    check((await page.inputValue("#start-name")) === A, `the name offered is "${await page.inputValue("#start-name")}"`);
    await buttonSays(page, "Log in");
    a.log.length = 0;
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await carryOn(a, A);
    const made = prompts(a);
    check(made.create === 0 && made.get === 1 && made.narrowed === 1, `prompts: ${JSON.stringify(made)}`);
    check((await sessionSub(a)) === A, `the app's session is ${await sessionSub(a)}`);
    return `prompts: ${JSON.stringify(made)}`;
});

/**
 * Somebody who is signed in makes a further account: through the sign-in provider, from the
 * accounts' own button, as another of the provider's identities (it gives each one account).
 */
const anotherThroughProvider = async (p, name) => {
    await p.page.goto(`${SIGN_IN}?step=account&app=${app}&path=/`);
    await p.page.click('#acct-list button[data-signup="provider"]', { timeout: T });
    const handle = p.handle;
    p.handle = `person-${name}`;
    try {
        // (The sign-up ends in the vault's window, which is `p.page` afterwards.)
        return await carryOn(p, name);
    } finally {
        p.handle = handle;
    }
};

await step(a, `signed in as ${A}, ${B} is made through the provider from the accounts' own button, with a passkey of its own; the sign-in page offers no way to create an account from ${A}`, async (page) => {
    // The address that led to "which of your accounts creates it" is the accounts now, and they do not offer it.
    await page.goto(`${SIGN_IN}?step=account&intent=new&app=${app}&path=/`);
    await page.waitForSelector(`#view-account:not([hidden]) #acct-list button:has-text("Continue as ${A}")`, { timeout: T });
    await page.waitForSelector('#acct-list button[data-signup="provider"]', { timeout: T });
    const offered = await page.locator("#acct-list button").allInnerTexts();
    check(!offered.some((t) => /Create another account|from one of yours|Create with/.test(t)), `the accounts offer: ${offered.join(" | ")}`);
    check(!(await visible(page, "#view-welcome:not([hidden])")), "the first screen is shown to name a further account");
    const did = await anotherThroughProvider(a, B);
    const made = prompts(a);
    check(made.create === 1, `${made.create} passkeys were created`);
    const keys = await passkeys(a);
    check(keys.length === 2, `the device has ${keys.length} passkeys`);
    check(keys.map((k) => k.says).sort().join() === [says(A), says(B)].sort().join(), `the passkeys say ${keys.map((k) => k.says)}`);
    page = a.page;
    const r = await record(a, B);
    check(!!r && r.partner !== A, `${B} has ${A} for its recovery partner: it was created by ${A}`);
    // A SIGN-UP THAT BEGAN AT AN APP'S ACCOUNT STEP DOES NOT COME BACK TO THE APP AS THE NEW ACCOUNT
    // (gofractally/psibase#2532): the new account is signed in at Home, and the app is still entered as the account
    // it had. The visitor chooses the new one for the app as any other of this device's: no passkey is asked for.
    check((await sessionSub(a)) === A, `after ${B} signed up the app's session is ${await sessionSub(a)}`);
    a.log.length = 0;
    await page.goto(`${SIGN_IN}?step=account&app=${app}&path=/`);
    await page.click(`text=Continue as ${B}`);
    await carryOn(a, B, { switching: true });
    check(prompts(a).create === 0 && prompts(a).get === 0, `choosing ${B} for the app asked for a passkey: ${JSON.stringify(prompts(a))}`);
    check((await sessionSub(a)) === B, `the app's session is ${await sessionSub(a)}`);
    const device = (await remembered(a)).accounts ?? { accounts: [] };
    // (read on the app's page: nothing of the supervisor's is there)
    return `prompts: ${JSON.stringify(made)}; did: ${did.join(", ")}; partner ${r.partner}; ${device.accounts?.length ?? 0} accounts readable from the app's page`;
});

await step(a, `back to ${A} from the account step: no passkey`, async (page) => {
    await page.goto(`${SIGN_IN}?step=account&app=${app}&path=/`);
    await page.click(`text=Continue as ${A}`);
    await carryOn(a, A, { switching: true });
    const made = prompts(a);
    check(made.create === 0 && made.get === 0, `prompts: ${JSON.stringify(made)}`);
    check((await sessionSub(a)) === A, `the app's session is ${await sessionSub(a)}`);
    return "no prompt";
});

await step(a, `the chain cannot be asked: on a browser that still lists ${A}, another passkey presented for ${A} signs nobody in`, async (page) => {
    // The session ends without a sign-out, so the browser still lists A as
    // an account it holds the signing key of. Someone at this browser
    // names A and presents a passkey that is not A's, at a moment when the
    // account cannot be read from the chain.
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await page.evaluate((name) => {
        localStorage.removeItem("psibase.guest-session.v1");
        // Without the note of which passkey opened A, the device offers
        // whatever it has.
        const device = JSON.parse(localStorage.getItem("psibase.accounts.v1"));
        for (const entry of device.accounts) if (entry.name === name) delete entry.credentialId;
        localStorage.setItem("psibase.accounts.v1", JSON.stringify(device));
    }, A);
    await a.context.clearCookies();
    // The device has both passkeys. With A's taken away, the one that can
    // be picked for the name A is B's: the wrong one. (A passkey put back
    // on a virtual device no longer gives its secret, so it stays away.)
    const keys = await passkeys(a);
    check(keys.length === 2, `the device has ${keys.length} passkeys`);
    const ofA = keys.find((k) => k.says === says(A));
    await a.cdp.send("WebAuthn.removeCredential", { authenticatorId: a.authenticatorId, credentialId: ofA.credentialId });
    const listed = ((await remembered(a)).accounts?.accounts ?? []).filter((e) => e.held !== false).map((e) => e.name);
    check(listed.includes(A), `the browser lists ${listed.join(", ") || "nobody"}`);
    // The account's record cannot be read; everything else answers.
    const record = `${S}://auth-sig.${root}/pql`;
    let refused = 0;
    await page.route(record, (route) => {
        refused++;
        return route.abort();
    });
    await toFirstScreen(page);
    await page.fill("#start-name", A);
    await buttonSays(page, "Log in");
    a.log.length = 0;
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await page.waitForFunction(() => (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    const said = await notice(page);
    await page.unroute(record);
    check(refused > 0, "the account was never asked for");
    check(new URL(page.url()).host === `supervisor.${root}`, `the visitor was sent on to ${page.url()}`);
    check(said.includes("Could not check") && said.includes("nobody was signed in"), `the page said: "${said}"`);
    check((await sessionSub(a)) === undefined, `somebody was signed in: ${await sessionSub(a)}`);
    check(!(await remembered(a)).session, "a session was kept for a passkey that proved nothing");
    const made = prompts(a);
    check(made.create === 0 && made.get === 1, `prompts: ${JSON.stringify(made)}`);
    // With the chain answering, B's passkey opens B, as before.
    await page.fill("#start-name", B);
    await buttonSays(page, "Log in");
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await carryOn(a, B);
    check((await sessionSub(a)) === B, `the app's session is ${await sessionSub(a)}`);
    return `"${said}"; the record was refused ${refused} time(s); then ${B} signs in with its own passkey`;
});

await step(a, `on a browser that knows nothing, picking ${B}'s passkey for ${A} is named, and signs nobody in`, async (page) => {
    await signOutEverywhere(a);
    // The device has B's passkey only (the step before took A's away), so
    // the one that can be picked for the name A is the wrong one.
    const keys = await passkeys(a);
    check(keys.length === 1 && keys[0].says === says(B), `the device's passkeys say ${keys.map((k) => k.says)}`);
    await toFirstScreen(page);
    await page.fill("#start-name", A);
    await buttonSays(page, "Log in");
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await page.waitForFunction(() => (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    const said = await notice(page);
    check(said.includes(`That is the passkey for ${B}`) && said.includes(A), `the page said: "${said}"`);
    check((await sessionSub(a)) === undefined, `somebody was signed in: ${await sessionSub(a)}`);
    const left = await remembered(a);
    check(!left.session && left.accounts === null, `kept after the wrong passkey: ${JSON.stringify(left)}`);
    const made = prompts(a);
    check(made.create === 0, "a passkey was created");
    return `"${said}"`;
});

// ============================== a sign-up interrupted, and a session left over

const d = await person("D", true);
const D = readableName("fd1");
const D2 = readableName("fe1");

await step(d, `a name that is not an account greys out Log in: ${D} is said to be no account, and no passkey is made`, async (page) => {
    await toFirstScreen(page);
    await page.fill("#start-name", D);
    // For a stranger the button only ever logs in, whatever is typed.
    await page.waitForTimeout(900);
    await buttonSays(page, "Log in");
    // The button is greyed out for a name that is not an account, and the
    // page says so without being asked; pressing Enter does nothing.
    await page.waitForFunction(() => (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    check(await page.locator("#btn-create").isDisabled(), "Log in can be pressed for a name that is not an account");
    await page.press("#start-name", "Enter");
    await page.waitForTimeout(600);
    const said = await notice(page);
    check(said.includes(`There is no account called ${D}`) && said.includes("New here?"), `the page said: "${said}"`);
    // An empty field: greyed out too. An account's name: usable.
    await page.fill("#start-name", "");
    await page.waitForTimeout(600);
    check(await page.locator("#btn-create").isDisabled(), "Log in can be pressed with no name");
    check(await visible(page, "#view-welcome:not([hidden])"), "the first screen was left");
    check(await visible(page, PROVIDER), "the provider's button is not offered");
    check(!d.visited.some((u) => u.includes("step=account") || u.includes("passkey.html")), `the visitor was sent on: ${d.visited.join(" > ")}`);
    check(prompts(d).create === 0 && prompts(d).get === 0, `a passkey was asked for: ${JSON.stringify(prompts(d))}`);
    check((await passkeys(d)).length === 0, "a passkey was made");
    const left = await remembered(d);
    check(!left.session && !left.passkey && left.accounts === null, `left behind: ${JSON.stringify(left)}`);
    check((await signUpKept(d)) === null, "a sign-up was started");
    return `"${said}"`;
});

await step(d, "a name too short for a username is said to be, on the invite's own page, and cannot be created; leaving it keeps nothing in this browser and makes no passkey", async (page) => {
    const short = `d${rand().slice(0, 3)}`;
    await toNameScreen(d, short);
    check(new URL(page.url()).host === `invite.${root}`, `the name is asked for at ${page.url()}`);
    check((await nameHint(page)) === "8 or more lowercase letters, digits or hyphens, starting with a letter.", `before a name is typed the page says: "${await nameHint(page)}"`);
    await page.fill(`${NAME_FORM} #handle`, short);
    await page.waitForFunction(() => document.getElementById("handle-says")?.classList.contains("bad"), null, { timeout: T });
    const rule = await nameHint(page);
    check(rule.length > 0 && !rule.includes("is free"), `of a name of ${short.length} characters the page says: "${rule}"`);
    check(await page.locator(`${NAME_FORM} button[type="submit"]`).isDisabled(), "a name that is too short can be created");
    await snap(d, "name-screen-short");
    // They leave and come back to the app later. Nothing of a sign-up is kept in this browser but the invite's
    // address, so the app asks who they are from the start, and no passkey was made.
    await toFirstScreenOrStep(page);
    await welcome(page);
    check(prompts(d).create === 0 && prompts(d).get === 0 && (await passkeys(d)).length === 0, "a passkey was made before a name was chosen");
    check((await page.inputValue("#start-name")) === "", `the name field holds "${await page.inputValue("#start-name")}"`);
    const left = await remembered(d);
    check(!left.session && !left.passkey && !left.accounts?.pendingName, `left behind: ${JSON.stringify(left)}`);
    check((await signUpKept(d)) === null, "a session of the sign-up's own is kept");
    return `"${short}": "${rule}"; then the first screen, with nothing kept`;
});

await step(d, `a name typed with capitals is written as an account's is: ${D2} is created, with one passkey named for it`, async (page) => {
    d.log.length = 0;
    await toNameScreen(d, `9${rand().toUpperCase()}Zq`);
    // (The invite's page proposes no name: the provider's handle is not carried to it.)
    await page.locator(`${NAME_FORM} #handle`).pressSequentially(D2.toUpperCase());
    check((await page.inputValue(`${NAME_FORM} #handle`)) === D2, `"${D2.toUpperCase()}" typed is "${await page.inputValue(`${NAME_FORM} #handle`)}" in the field`);
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), D2, { timeout: T });
    await snap(d, "name-screen");
    const did = await carryOn(d, D2);
    page = d.page;
    check(did.join() === "name,to-app,continue", `the visitor had to: ${did.join(", ")}`);
    check(d.nameForm.button === "Create passkey", `the button said "${d.nameForm.button}"`);
    check(prompts(d).create === 1 && prompts(d).get === 0, `prompts: ${JSON.stringify(prompts(d))}`);
    check((await sessionSub(d)) === D2, `the app's session is ${await sessionSub(d)}`);
    const keys = await passkeys(d);
    check(keys.length === 1 && keys[0].says === says(D2), `the device's passkeys say ${keys.map((k) => k.says)}`);
    return `created as ${D2}; prompts ${JSON.stringify(prompts(d))}`;
});

await step(d, "a session left over with no account behind it starts on the first screen, and asks for nothing", async (page) => {
    // As an earlier version of the page, or a passkey that turned out not
    // to be an account's, left it: a session, and nothing that says whose.
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await page.evaluate(() => {
        localStorage.removeItem("psibase.has-passkey.v1");
        localStorage.removeItem("psibase.accounts.v1");
    });
    await d.context.clearCookies();
    d.log.length = 0;
    await page.goto(`${S}://${app}.${root}/`);
    await welcome(page);
    check(new URL(page.url()).host === `supervisor.${root}`, `a step of a sign-up is shown, at ${page.url()}`);
    check((await page.inputValue("#start-name")) === "", `the name field holds "${await page.inputValue("#start-name")}"`);
    const made = prompts(d);
    check(made.get === 0 && made.create === 0, `a passkey was asked for: ${JSON.stringify(made)}`);
    check(!(await remembered(d)).session, "the left-over session was kept");
    // And from there it is an ordinary log-in.
    await page.fill("#start-name", D2);
    await buttonSays(page, "Log in");
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await carryOn(d, D2);
    check(prompts(d).create === 0 && prompts(d).get === 1, `prompts: ${JSON.stringify(prompts(d))}`);
    check((await sessionSub(d)) === D2, `the app's session is ${await sessionSub(d)}`);
    return `first screen; then ${D2} logs in with ${JSON.stringify(prompts(d))}`;
});

// ================================== the name is taken while its owner is verified

const f = await person("F", true);
const F = readableName("ff1");
const F2 = readableName("fg1");
f.handle = `person-${rand()}`;

await step(f, `${F} is taken while its owner is choosing it: "Create passkey" opens the vault's window, which asks first, makes no passkey and goes; the invite's page says so, and another name gets the one passkey`, async (page) => {
    await toFirstScreen(page);
    await toNameScreen(f, f.handle);
    await page.fill(`${NAME_FORM} #handle`, F);
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), F, { timeout: T });
    // Meanwhile somebody else, already signed in, makes an account of
    // that name (through the provider, as every account is made).
    await anotherThroughProvider(d, F);
    const theirs = JSON.stringify(await record(d, F));
    check(theirs !== "null" && theirs !== undefined, `${F} was not made by the other visitor`);
    // The first visitor goes on with the name the page called free.
    f.log.length = 0;
    const { vault, release } = await openVault(f, page);
    await until("the vault's window goes", () => vault.isClosed());
    release();
    await page.waitForSelector(`${NAME_FORM} [role="alert"]:not([hidden])`, { timeout: T });
    const said = await inviteAlert(page);
    check(said.includes("taken"), `the invite's page said: "${said}"`);
    check(await visible(page, `${NAME_FORM} #handle:not([disabled])`), "the name is not asked for again where it can be changed");
    check(prompts(f).create === 0 && prompts(f).get === 0, `a passkey was asked for: ${JSON.stringify(prompts(f))}`);
    check((await passkeys(f)).length === 0, `the device has a passkey for a name that was never ${F}'s: ${(await passkeys(f)).map((k) => k.says)}`);
    // Another name, on the same page, with the same invite: the same person need not be
    // verified again, and the passkey is made for that name.
    const did = await carryOn(f, F2);
    check(did.join() === "name,to-app,continue", `the visitor had to: ${did.join(", ")}`);
    check(prompts(f).create === 1 && prompts(f).get === 0, `prompts: ${JSON.stringify(prompts(f))}`);
    check((await sessionSub(f)) === F2, `the app's session is ${await sessionSub(f)}`);
    const now = await passkeys(f);
    check(now.length === 1 && now[0].says === says(F2), `the device's passkeys say ${now.map((k) => k.says)}`);
    const owner = JSON.stringify(await record(f, F));
    check(owner === theirs, `${F} changed hands: its record was ${theirs} and is ${owner}`);
    return `"${said}"; no passkey for ${F}; then ${F2}: ${did.join(", ")}, passkeys say ${now.map((k) => k.says).join(", ")}`;
});

// (The same identity twice: with a provider that has a page, where the handle says who signs in. The development
// provider gives every sign-up an identity of its own, so there this cannot be asked. NOT RUN since sign-up became an
// invite, gofractally/psibase#2532: the chains it was run on then had the development provider.)
if (DEV_PROVIDER) console.log("skip a provider sign-in that already has an account is told to log in or recover — the development provider gives every sign-up an identity of its own");
else await step(await person("E", true), `a provider sign-in that already has an account is not asked for a username: it is told to log in or recover, no passkey is made, and nothing is kept`, async (page) => {
    const e = people.at(-1);
    await toFirstScreen(page);
    // The same person as ${F2}'s owner, on a browser that knows nothing.
    await page.click(PROVIDER);
    await page.waitForSelector("#providers button", { timeout: T });
    await page.click("#providers button >> nth=0");
    await page.waitForSelector("#login", { timeout: T });
    await page.fill("#login", f.handle);
    await page.click("#approve");
    // The provider sends them back to the sign-up service's first page, which says so.
    await page.waitForFunction(() => /has an account already/.test(document.getElementById("notice")?.textContent ?? ""), null, { timeout: T });
    check(new URL(page.url()).host === `x-signup.${root}` && new URL(page.url()).pathname === "/", `it is said at ${page.url()}`);
    check(!/provider_error/.test(page.url()), `the address keeps the word for it: ${page.url()}`);
    const said = (await page.locator("#notice").innerText()).trim();
    check(said.includes("has an account already") && said.includes("Log in") && said.includes("Recover"), `the page said: "${said}"`);
    // Which account is not said to someone who has shown no passkey.
    check(!said.includes(F2), `the page named the account: "${said}"`);
    check(new URL(page.url()).host !== `invite.${root}`, "an invite was made, and a username is asked for");
    check((await passkeys(e)).length === 0 && prompts(e).create === 0, "a passkey was made");
    const left = await remembered(e);
    check(!left.session && !left.passkey && left.accounts === null, `left behind: ${JSON.stringify(left)}`);
    check((await signUpKept(e)) === null, "the sign-up's own session is still kept");
    return `"${said}"`;
});

// ============================= the visitor's own account, and a page cut off

const g = await person("G", true);
const G = readableName("fh1");
g.handle = `person-${rand()}`;

await step(g, `${G} is created on the chain but neither window hears so: coming back, the app asks who this is, the name and the passkey that was made sign ${G} in, and no second passkey is made`, async (page) => {
    await toFirstScreen(page);
    await toNameScreen(g, g.handle);
    await page.fill(`${NAME_FORM} #handle`, G);
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), G, { timeout: T });
    // The invite's page sends the creating transaction, and the node's answer never reaches it: so the vault's
    // window, which waits for the invite's page, never hears either.
    await page.route(CREATION, async (route) => {
        await route.fetch().catch(() => undefined);
        // (Never answered: the windows are closed while they wait.)
    });
    const { vault } = await openVault(g, page);
    for (const end = Date.now() + 90000; ; ) {
        if (Date.now() > end) throw new Error(`${G} was not created`);
        // (Read as somebody who is signed in: a stranger's request for a record is not answered.)
        if (await record(d, G).catch(() => undefined)) break;
        // (A passkey asked for before this window had the device, or without a press: the page offers the press.)
        if (await visible(vault, "#act:not([hidden])")) await vault.click("#act").catch(() => {});
        await vault.waitForTimeout(300);
    }
    check(new URL(vault.url()).host === `vault.${root}`, `while the account is made the visitor is at ${vault.url()}`);
    // Both are left. The account exists; nothing was left for the app, and this browser is signed in nowhere.
    // (The vault's window is kept, on an empty page: the passkey made in it opens the account only there.)
    await vault.goto("about:blank");
    await page.close();
    g.page = page = vault;
    check((await sessionSub(g)) === undefined, `the app's session is ${await sessionSub(g)}`);
    check((await passkeys(g)).length === 1, `the device has ${(await passkeys(g)).length} passkeys`);
    g.log.length = 0;
    // Coming back: the app asks who this is, from the start. The name, and the passkey made for it.
    await toFirstScreenOrStep(page);
    await welcome(page);
    await page.fill("#start-name", G);
    await buttonSays(page, "Log in");
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await carryOn(g, G);
    check((await sessionSub(g)) === G, `the app's session is ${await sessionSub(g)}`);
    const made = prompts(g);
    check(made.create === 0 && made.get >= 1, `prompts: ${JSON.stringify(made)}`);
    const keys = await passkeys(g);
    check(keys.length === 1 && keys[0].says === says(G), `the device's passkeys say ${keys.map((k) => k.says)}`);
    return `created while neither window heard; then logged in by name with ${JSON.stringify(made)}; one passkey, ${keys[0].says}`;
});

// ====================== a passkey that does not open the account it was made for

const h = await person("H", true);
const H = readableName("fi1");
h.handle = `person-${rand()}`;

/** The record of the account the other visitor made under the name, as it was made. */
let madeH;
await step(h, `a passkey made for ${H}, which went to somebody else: in a browser that cannot remove it the vault's window says to delete it; picked for ${H} later, it is said to be what it is and removed`, async (page) => {
    // First on a browser that has no way to tell a password manager to
    // drop a passkey (an older one), while the mark below is set.
    await h.context.addInitScript(() => {
        try {
            if (window.PublicKeyCredential && window.localStorage.getItem("test.no-signal")) {
                Object.defineProperty(window.PublicKeyCredential, "signalUnknownCredential", { value: undefined, configurable: true });
            }
        } catch {
            // A frame with no storage of its own.
        }
    });
    // (The mark is read where the passkey is used and its password manager
    // is told things: on the vault's origin, gofractally/psibase#2334.)
    await page.goto(`${S}://vault.${root}/common/chainid`);
    await page.evaluate(() => localStorage.setItem("test.no-signal", "1"));
    await toFirstScreen(page);
    await toNameScreen(h, h.handle);
    await page.fill(`${NAME_FORM} #handle`, H);
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), H, { timeout: T });
    // The passkey is made for a name that is free, in the vault's window. Somebody else takes the name in the
    // instant between that and the account being created: here, while the creating transaction, which the invite's
    // page sends when the vault's window has told it the keys, is held.
    let held = 0;
    await page.route(CREATION, async (route) => {
        if (held++ === 0) {
            // (Through the provider, as every account is made.)
            await anotherThroughProvider(d, H);
            madeH = JSON.stringify(await record(d, H));
        }
        await route.continue();
    });
    // (The vault's window closes itself when a sign-up ends without an account. Here it is a browser that does not
    // close it, which the page has words for: the passkey made in that window is on that window's device only, and
    // the rest of this step picks it there.)
    await h.context.addInitScript(() => {
        if (location.pathname === "/passkey.html" && new URLSearchParams(location.search).get("do") === "invite") window.close = () => {};
    });
    const { vault } = await openVault(h, page);
    // The vault's window says so, in its own words, and what becomes of the passkey it made.
    await until("the vault's window says the account was not created", async () => {
        if (await visible(vault, '#act:not([hidden]):has-text("Choose another name")')) return true;
        // (A passkey asked for before this window had the device, or without a press: the page offers the press.)
        if (await visible(vault, "#act:not([hidden])")) await vault.click("#act").catch(() => {});
        return false;
    }, 150000);
    await page.unroute(CREATION);
    check(held > 0, "the account's creation was never asked for");
    check(!!madeH && madeH !== "null", `${H} was not made by the other visitor`);
    const first = (await vault.locator("#lede").innerText()).trim();
    check(first.includes(`${H} was taken`) && first.includes("you can delete it from your password manager"), `the vault's page said: "${first}"`);
    const made = await passkeys(h);
    check(made.some((k) => k.says === says(H)), "the passkey is gone from a device that was never told to drop it");
    check((await sessionSub(h)) === undefined, `somebody was signed in: ${await sessionSub(h)}`);
    // "Choose another name": the invite's page is told, and asks again, with the same invite; the vault's window
    // says it can be closed. And they give up.
    await vault.click("#act");
    await vault.waitForSelector("text=You can close this window", { timeout: T });
    await page.waitForSelector(`${NAME_FORM} [role="alert"]:not([hidden])`, { timeout: T });
    const second = await inviteAlert(page);
    check(second.includes("taken"), `the invite's page said: "${second}"`);
    check(await visible(page, `${NAME_FORM} #handle:not([disabled])`), "the name is not asked for again where it can be changed");
    await page.close();
    h.page = page = vault;
    await toFirstScreenOrStep(page);
    await welcome(page);
    check((await signUpKept(h)) === null, "a session of the sign-up's own is kept");
    // Later, on a browser that can, the same person tries the name again.
    // The device offers what it has: that passkey.
    await page.goto(`${S}://vault.${root}/common/chainid`);
    await page.evaluate(() => localStorage.removeItem("test.no-signal"));
    await toFirstScreen(page);
    await page.fill("#start-name", H);
    await buttonSays(page, "Log in");
    h.log.length = 0;
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await page.waitForFunction(() => (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    const said = await notice(page);
    check(said.includes(`That passkey was made for ${H}`) && said.includes("does not open") && said.includes("told to remove it"), `the page said: "${said}"`);
    check(!(await passkeys(h)).some((k) => k.says === says(H)), "the passkey is still on the device");
    check((await sessionSub(h)) === undefined, `somebody was signed in: ${await sessionSub(h)}`);
    const left = await remembered(h);
    check(!left.session && !left.passkey, `left behind: ${JSON.stringify(left)}`);
    check(prompts(h).create === 0 && prompts(h).get === 1, `prompts: ${JSON.stringify(prompts(h))}`);
    check(JSON.stringify(await record(d, H)) === madeH, `${H} changed hands: its record was ${madeH} and is ${JSON.stringify(await record(d, H))}`);
    return `first: "${first}"; then: "${said}"`;
});

// ======================== a name this browser already holds an account of
//
// THE VAULT'S WINDOW MAKES NO PASSKEY FOR A NAME WHOSE ACCOUNT THIS BROWSER HOLDS (Vault ui src/passkey/page.ts
// `heldHere`, read before the invitation's page is asked where the sign-up stands): a passkey made for a name takes
// the place of the one a passkey manager keeps for that name. The invitation's page is told `held-here` and says what
// can be done (Invite ui src/create.ts `FAILED` and `AFTER`: another name), and the window goes, as after every refusal.
//
// HOW A PERSON ARRIVES: WITH TWO INVITATIONS OPEN IN ONE BROWSER. The invitation's page checks a name as it is typed
// and never on the press, and for a name that is an account already it offers no press at all. So the name is typed
// in the first invitation's tab and found free; the second invitation, in a second tab, makes the account under that
// name, in this browser; the first tab's button is still live, and it is pressed.
//
// THE STEP HOLDS THE VAULT'S PAGE AS MENDED: `held-here` ends as every other refusal does, by
// `endInvite`, and the window closes itself. On pages that have `heldHere` without that mend the window rests on a
// screen of its own ("You already have this account"), and the step's first hold is red and says so; on pages without
// `heldHere` the window asks the invitation's page, which says the name was taken, and the hold of what it says is red.
// (A browser that does not close the window: what the window then says, "You can close this window", is waited for in
// ${H}'s step, above, where the walk keeps the window from closing. Here the browser closes it, and that is held.)
// WHAT THE DEVICE'S HOLD CAN SEE: a virtual passkey device is one window's, so a passkey made in the window that was
// refused would be on that window's device, which goes with it. Of that the walk holds how often a passkey was made
// and asked for; the device read afterwards is the one ${J}'s passkey was made on.
// NOT WALKED: the same invitation's link opened twice (that invitation is used by then, and its page still offers another name).
// NOT WALKED: `heldHere`'s second branch, a signing key of the account in this browser and no vault of it.
// NOT WALKED ON: the sign-up under the other name; the step ends at the button that can be pressed for it.

const j = await person("J", true);
const J = readableName("fj1");
const J2 = readableName("fk1");
j.handle = `person-${rand()}`;

await step(j, `${J} is typed and found free in one invitation's tab, and is then made an account by a second invitation in another tab of this browser: "Create passkey" in the first tab opens the vault's window, which makes no passkey and goes; the invitation's page says this browser already holds the name, and offers the press again once another name is typed; nothing of ${J} is changed`, async (page) => {
    const HANDLE = `${NAME_FORM} #handle`;
    const PRESS = `${NAME_FORM} button[type="submit"]`;
    const foundFree = (where, name) => where.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
    // THE FIRST INVITATION, in the tab the visitor came in: the name is typed and found free, and the tab is left so.
    await toFirstScreen(page);
    await toNameScreen(j, j.handle);
    await page.fill(HANDLE, J);
    await foundFree(page, J);
    // THE SECOND INVITATION, in a second tab of the same browser, by the same road and as another of the provider's
    // identities (it gives each one account). The tab has a device of its own: a virtual passkey device is one page's.
    const tab = await j.context.newPage();
    Object.assign(j, { page: tab }, await equip(j, tab, j.hasPrf));
    await toFirstScreen(tab);
    await toNameScreen(j, `person-${rand()}`);
    // (Two invitations, and not one opened twice: each tab's address without its fragment, which is the invitation's secret.)
    const invitations = [page, tab].map((at) => new URL(at.url())).map((at) => `${at.host}${at.pathname}`);
    check(invitations.every((at) => at.startsWith(`invite.${root}/i/`)) && invitations[0] !== invitations[1], `the two tabs are not at two invitations: ${invitations.join(" and ")}`);
    // It makes ${J}, in this browser: the sign-up ends in Home, in the vault's window, which is the visitor's from here.
    const did = await carryOn(j, J, { host: `home.${root}` });
    check(did.join() === "name", `in the second tab the visitor had to: ${did.join(", ")}`);
    await j.invitePage.close().catch(() => {});
    // WHAT THIS BROWSER HOLDS OF ${J} NOW, before the press. (The window ${J}'s passkey was made in is kept: `kept`.)
    const kept = { page: j.page, cdp: j.cdp, authenticatorId: j.authenticatorId };
    check(prompts(j).create === 1, `the sign-up as ${J} made ${prompts(j).create} passkeys`);
    const had = await passkeys(j);
    check(had.length === 1 && had[0].says === says(J), `the device's passkeys say ${had.map((key) => key.says)}`);
    check((await sessionSub(j, "home")) === J, `Home's session is ${await sessionSub(j, "home")}`);
    // (Read as somebody who is signed in to the app: a stranger's request for a record is not answered.)
    const recordBefore = await record(d, J);
    check(!!recordBefore, `${J} was not made`);
    const keysBefore = (await vaultKeys(j)).filter((key) => key.account === J);
    check(keysBefore.length === 1, `the vault keeps ${keysBefore.length} keys of ${J} after its sign-up`);
    // BACK IN THE FIRST TAB, AS IT WAS LEFT: the name, the page's word that it is free, and a button that can be pressed.
    j.page = page;
    await page.bringToFront();
    const left = { name: await page.inputValue(HANDLE), says: await nameHint(page), press: await page.locator(PRESS).isEnabled() };
    check(left.name === J && left.says.includes(`${J} is free`) && left.press, `the first invitation's tab does not offer the press for the name it found free before the account was made (${JSON.stringify(left)}): this step's arrival is gone`);
    j.log.length = 0;
    const { vault, release } = await openVault(j, page);
    // THE VAULT'S WINDOW: gone by itself; or, on pages without the mend, resting on a screen of its own, which is read.
    const BARE = { closed: false, title: "You already have this account", lede: `${J} is in this browser. Log in with its passkey; a new one is not made for it here.` };
    const shown = async (id) => ((await vault.locator(id).innerText({ timeout: 1000 }).catch(() => "")) ?? "").trim();
    let rest;
    for (const end = Date.now() + T; !rest; ) {
        if (vault.isClosed()) rest = { closed: true };
        else {
            const at = { closed: false, title: await shown("#title"), lede: await shown("#lede") };
            if (vault.isClosed()) rest = { closed: true };
            else if (at.title === BARE.title || Date.now() > end) rest = at;
            else await new Promise((looked) => setTimeout(looked, 300));
        }
    }
    // (The device the visitor had before that window: the one ${J}'s passkey was made on.)
    release();
    hold(`the vault's window that "Create passkey" opened for ${J} in the first invitation's tab, this browser holding ${J} by then`, rest, { closed: true }, BARE);
    await page.waitForSelector(`${NAME_FORM} [role="alert"]:not([hidden])`, { timeout: T });
    const asked = prompts(j);
    hold(`the passkey at that press: how many were made, and how often one was asked for`, { made: asked.create, askedFor: asked.get }, { made: 0, askedFor: 0 }, { made: 1, askedFor: 0 });
    const now = await passkeys(j);
    hold(
        `the passkeys on the device ${J}'s was made on, after that press: what each says, and whether ${J}'s is the one made at its sign-up`,
        { say: now.map((key) => key.says), theOneMadeAtItsSignUp: now.some((key) => key.credentialId === had[0].credentialId) },
        { say: [says(J)], theOneMadeAtItsSignUp: true },
        { say: [says(J)], theOneMadeAtItsSignUp: false },
    );
    const said = await inviteAlert(page);
    hold(`what the first invitation's page says beside the name after that press`, said, "This browser already holds an account of that name. Choose another name.", "That name was taken a moment ago. Choose another.");
    const form = async () => ({ name: await page.inputValue(HANDLE), field: (await page.locator(HANDLE).isEnabled()) ? "open" : "closed", button: (await page.locator(PRESS).isEnabled()) ? "live" : "dead" });
    hold(`the first invitation's form with ${J} still in it, after that press`, await form(), { name: J, field: "open", button: "dead" }, { name: J, field: "open", button: "live" });
    await page.fill(HANDLE, J2);
    await foundFree(page, J2);
    hold(`the same form once another name, ${J2}, is typed and found free`, await form(), { name: J2, field: "open", button: "live" }, { name: J2, field: "open", button: "dead" });
    // NOTHING OF ${J} IS CHANGED: its record on the chain, the vault's one key of it, Home's session.
    const one = (seq) => (typeof seq === "number" ? seq + 1 : String(Number(seq) + 1));
    hold(`the chain's record of ${J} after that press`, await record(d, J), recordBefore, { ...recordBefore, active: { seq: one(recordBefore.active.seq) } });
    const keysAfter = (await vaultKeys(j)).filter((key) => key.account === J);
    hold(
        `the keys of ${J} the vault keeps after that press: how many, and whether the one it kept before is among them`,
        { keys: keysAfter.length, theOneKeptBefore: keysAfter.some((key) => key.id === keysBefore[0].id) },
        { keys: 1, theOneKeptBefore: true },
        { keys: 1, theOneKeptBefore: false },
    );
    hold(`whose session Home's host has in this browser after that press`, (await sessionSub(j, "home")) ?? null, J, null);
    // The sign-up under the other name is not walked on: the tab is left, and the visitor's window is again the one
    // ${J}'s passkey was made in.
    await page.close();
    Object.assign(j, kept);
    return `the window went by itself, with no passkey made or asked for; the invitation's page: "${said}"; its button dead for ${J} and live for ${J2}; ${J}'s record, its key in the vault and Home's session as they were`;
});

// =================================== a passkey that gives no secret (no PRF)

const c = await person("C", false);

await step(c, `${C} signs up with a passkey that gives no secret: its password is shown once, in a form a password manager saves`, async (page) => {
    await toFirstScreen(page);
    check((await page.locator('#start-form input[type="password"]').count()) === 0, "the first screen has a password field");
    const did = await signUp(c, C);
    check(did.includes("keep-password"), `no password was shown; did: ${did.join(", ")}`);
    check(did.indexOf("name") < did.indexOf("keep-password"), `the password came before the name: ${did.join(", ")}`);
    check(did.filter((d) => d === "keep-password").length === 1, "the password was shown more than once");
    check(c.keepForm.name === C && c.keepForm.readOnly, `the form's name field: ${JSON.stringify(c.keepForm)}`);
    check(c.keepForm.autocomplete === "new-password", `the password field is marked ${c.keepForm.autocomplete}`);
    check((c.password ?? "").length >= 40, `the password is "${c.password}"`);
    const keys = await passkeys(c);
    check(keys.length === 1 && keys[0].says === says(C), `the passkeys say ${keys.map((k) => k.says)}`);
    check((await sessionSub(c)) === C, `the app's session is ${await sessionSub(c)}`);
    return `did: ${did.join(", ")}; prompts: ${JSON.stringify(prompts(c))}`;
});

await step(c, `${C} logs in after signing out: the passkey, then its password on a screen of its own`, async (page) => {
    await signOutEverywhere(c);
    await toFirstScreen(page);
    check((await page.locator('#start-form input[type="password"]').count()) === 0, "the first screen has a password field");
    await page.fill("#start-name", C);
    await buttonSays(page, "Log in");
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    const did = await carryOn(c, C);
    check(did.join() === "enter-password", `the visitor had to: ${did.join(", ") || "nothing"}`);
    check(c.askForm.name === C, `the password screen named "${c.askForm.name}"`);
    check((await sessionSub(c)) === C, `the app's session is ${await sessionSub(c)}`);
    return `prompts: ${JSON.stringify(prompts(c))}`;
});

await step(c, `a mistyped password for ${C} cannot be sent: what is wrong is said in plain words beside the button, which is off; put right there, it signs in`, async (page) => {
    await signOutEverywhere(c);
    await toFirstScreen(page);
    await page.fill("#start-name", C);
    await buttonSays(page, "Log in");
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await page.waitForSelector("#fb-ask:not([hidden]) #fb-input", { timeout: T });
    // (The password is asked for on the vault's page. Its button is off while the field does not hold a whole
    // password, and the reason is beside it.)
    const beside = () =>
        page.evaluate(() => {
            const why = document.getElementById("fb-why");
            return { off: document.getElementById("fb-go").getAttribute("aria-disabled") === "true", why: why.getClientRects().length ? why.textContent.trim() : "" };
        });
    // One character lost in a copy.
    await page.fill("#fb-input", c.password.slice(0, -1));
    const short = await beside();
    check(short.off && short.why === "Too short: 51 of 52 characters.", `with a character lost, the button is ${short.off ? "off" : "on"} and beside it: "${short.why}"`);
    // One character that is another.
    await page.fill("#fb-input", c.password.slice(0, 30) + (c.password[30] === "2" ? "3" : "2") + c.password.slice(31));
    const typo = await beside();
    const said = typo.why;
    check(typo.off && said === `There is a typo in this password. Check the entry for ${C} in your password manager.`, `with a character changed, the button is ${typo.off ? "off" : "on"} and beside it: "${said}"`);
    check(!/WIF|check digits|private key/i.test(`${short.why} ${said}`), `the page said: "${short.why}" and "${said}"`);
    check(await visible(page, "#fb-ask:not([hidden]) #fb-input"), "the password screen went away");
    check((await sessionSub(c)) === undefined, `somebody was signed in: ${await sessionSub(c)}`);
    // Put right on the same screen: no second passkey prompt.
    c.log.length = 0;
    await page.fill("#fb-input", c.password);
    check(!(await beside()).off, "with the right password in the field, the button is off");
    await page.click("#fb-go");
    await carryOn(c, C);
    check(prompts(c).get === 0, `the passkey was asked for again: ${JSON.stringify(prompts(c))}`);
    check((await sessionSub(c)) === C, `the app's session is ${await sessionSub(c)}`);
    return `"${said.slice(0, 90)}…"; then in with no further passkey prompt`;
});

await step(c, `a well-formed password that is not ${C}'s opens nothing, and the page says the password is wrong`, async (page) => {
    await signOutEverywhere(c);
    await toFirstScreen(page);
    await page.fill("#start-name", C);
    await buttonSays(page, "Log in");
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await page.waitForSelector("#fb-ask:not([hidden]) #fb-input", { timeout: T });
    // Another account's password: well formed, and not this passkey's.
    await page.fill("#fb-input", process.env.OTHER_PASSWORD ?? "KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn");
    await page.click('#fb-form button[type="submit"]');
    await page.waitForFunction(() => (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    const said = await notice(page);
    check(/password/i.test(said) && said.includes(C), `the page said: "${said}"`);
    check(!/WIF|check digits|private key/i.test(said), `the page said: "${said}"`);
    check((await sessionSub(c)) === undefined, `somebody was signed in: ${await sessionSub(c)}`);
    return `"${said}"`;
});

// ================ brought to a second browser by its key, and "Sign out" in Home's menu
//
// SIGNING OUT REMOVES KEYS (gofractally/psibase#3409). An account's signing key can be brought to a browser as a key:
// pasted on the sign-in page ("Sign in with a key file"), checked against the chain, and kept by the vault from then
// on, where it signs. "Sign out" in Home's menu promises that nobody gets back in as the account from that browser
// without the key.
//
// THE STEP. ${K} is made in one browser, and its signing key is exported there (the accounts' own "Export signing
// key": shown on the vault's page, after the passkey). In a SECOND browser, which has no passkey of ${K}'s, the key is
// pasted on the sign-in page; ${K} is used there, in the app and in Home; and "Sign out" is pressed in Home's menu.
// Then the wallet's own address is opened in that second browser. FROM THERE NOTHING IS PRESSED, no key is pasted,
// and the device answers no passkey question by itself. The tab is given REST_MS to come to rest (STILL_MS without
// moving, or in the wallet as ${K}), and where it rests is read.
// HELD, by `hold`: the tab does not end in the wallet as ${K}. (It was this walk's open line until the vault kept a
// key that is brought in under the name of the account it is for.) WHERE THE TAB ENDS IS TOLD, not held: where it
// came to rest, by which road, and what was asked on the way. Told beside it, as found and not held: what the vault
// keeps in the second browser after the key was pasted and after the sign-out (how many keys, and whether each is
// filed under an account's name).
// HELD ON THE WAY, by `hold`: after "Sign out" in Home's menu, Home's host has nobody's session in that browser (with
// that not so, the last line would say nothing of a sign-out).
// THE KEY IS PRINTED NOWHERE, AND NO PICTURE CAN BE TAKEN WHILE IT IS ON A PAGE, WHATEVER FAILS. Each of the two
// windows is marked before the key can be on its page (signin-lib.mjs `secretOn`: the first before "Export signing
// key" is pressed, the second before the key is typed), and the mark comes off only once the walk has read that the
// page shows the key nowhere, in no frame's text and in no field (`showsSecret`, HELD by `hold`). Of a marked window
// the library takes no picture, a failed step does not read the text, and it prints the end of the window's log only
// once the walk has said the key, which those lines then do not hold (secret-on-page.mjs, held by its selftest):
// a step that fails in between never takes the mark off. What types the key fails in words of the walk's own (the
// browser library's say what was to be typed), and the sign-in page's notice is told at a failure of the import only
// where it does not hold the key.
// AND NO LINE OF THIS PROCESS HOLDS THE KEY ONCE IT IS READ: the walk says the key as soon as it has it (signin-lib.mjs
// `secretRead`), and every line the process writes from then on has fixed words where the key, or a piece of it of 16
// characters or more, stood (secret-on-page.mjs `secretLines`, held by its selftest): the end of a window's log at a
// failure too, and an error nobody caught.
// EACH WINDOW'S LOG HOLDS THE KEY NOWHERE, HELD by `hold` beside each page's line, before the mark comes off
// (`logHoldsSecret`): the lines the walk keeps of the window's console, its page errors and the requests that were
// answered with a status of 400 or more, from before the key could be on the page. What the log keeps is the first
// 300 characters of a line: a key a page wrote further on in a line is in no line the walk can print, and is not seen
// by this hold.
// THE WAY BACK IN, AFTER THAT (gofractally/psibase#3409): an account the dock signed out is in again only by its own
// log-in on the sign-in page, and for ${K} in the second browser that is its key file: it has no passkey there. The
// sign-in page's accounts are opened for the wallet in that tab. HELD, by `hold`: the row for ${K} reads "Log in as
// ${K} with a key file"; its press opens the form for one with the name filled in and the caret in the key's field,
// and asks for no passkey; with the key pasted there (the window marked from before it is typed; the page and the log
// held as above before the mark comes off) the wallet's host has ${K}'s session. THEN A SIGN-IN PAGE IS STARTED ANEW
// (its accounts, opened for the wallet once more) AND THE WALLET'S OWN ADDRESS IS OPENED ONCE MORE, nothing pressed and
// no passkey question answered. HELD: the row reads "Continue as ${K}", and the tab ends in the wallet as ${K}. The
// log-in ended the sign-out, and a sign-in page that starts later does not sign the account out again.
// WHAT THOSE LAST TWO LINES DO NOT SHOW: the note the dock's sign-out leaves for the sign-in pages (left-list.ts) is
// taken up by the first of them that starts, and in this step one starts before the key is pasted. That a log-in made
// on a page loaded BEFORE the sign-out drops a note no page has taken up yet (device.ts `rememberOnDevice`) is with
// the pages' unit tests, and is not walked.
// NOT WALKED: a browser that keeps a framed origin's storage apart under each site (the key is then under the sign-in
// pages only); an app the account chose by the accounts' own list; the switching page; the first screen's "Log in"
// for such an account, where the sign-in pages hold no session of their own.

const K = readableName("fl1");
const HOME = `${S}://home.${root}`;
/** The first browser: ${K} is made here, and its signing key exported. */
const k = await person("K", true);
k.handle = `person-${rand()}`;
/** The second browser, which has no passkey of ${K}'s: the key is pasted here. */
const l = await person("L", true);
/** How long the second browser's tab is given to come to rest once the wallet's own address is opened, nothing pressed. */
const REST_MS = 90000;
/** A tab that has not moved for this long has come to rest where it stands. */
const STILL_MS = 15000;
/** A road in few words: the first name of each host and the path, the tab's addresses in their order. No query: a query carries what is repeated nowhere. */
const roadOf = (visited) =>
    visited
        .map((address) => new URL(address))
        .map((at) => `${at.host.split(".")[0]}${at.pathname}`)
        .filter((at, i, all) => at !== all[i - 1])
        .join(" > ") || "nowhere";
/** What the vault keeps in `p`'s browser, in every place of its: of each key, whether it is filed under an account's name, and whose. No key's id is said. */
const keptBy = async (p) => (await vaultKeys(p, { everyPlace: true })).map((key) => (key.account ? `one under ${spelled(key.account)}'s name` : "one under no account's name")).join(", ") || "no key";
/**
 * Whether `secret` is anywhere a picture of `p`'s window or its text could show it: in the text of one of its frames
 * as it is laid out, or in a field of one. Says nothing of where. THE SECRET IS HANDED TO NO PAGE: what each frame
 * shows is read out and looked through here, and kept nowhere. A frame that is gone shows nothing; one that could not
 * be read, asked twice, is taken for one that shows it.
 */
const showsSecret = async (p, secret) => {
    const shown = (frame) => frame.evaluate(() => [document.body?.innerText ?? "", ...[...document.querySelectorAll("input, textarea")].map((field) => String(field.value ?? ""))]);
    for (const frame of p.page.frames()) {
        const texts = await shown(frame)
            .catch(() => shown(frame))
            .catch(() => (frame.isDetached() ? [] : undefined));
        if (!texts || texts.some((text) => text.includes(secret))) return true;
    }
    return false;
};
/** The account's epoch as the vault's host keeps it in `p`'s browser (its cookie there); "none" where there is none. */
const epochOf = async (p, name) => (await p.context.cookies(`${S}://vault.${root}/`)).find((cookie) => cookie.name === `__Host-VE-${name}`)?.value ?? "none";

await step(k, `BROUGHT TO A SECOND BROWSER BY ITS KEY, THEN "SIGN OUT" IN HOME'S MENU (gofractally/psibase#3409): ${K} is made in one browser and its signing key exported there; in a second browser the key is pasted on the sign-in page, ${K} is used in the app and in Home, and "Sign out" is pressed in Home's menu. Then the wallet's own address is opened in that second browser: nothing is pressed, no key is pasted, and the device answers no passkey question. HELD AS THE RULE SAYS (signing out removes keys): the tab does not end in the wallet as ${K} without the key being asked for again. AND ITS WAY BACK IN IS ITS KEY FILE: the sign-in page's row for ${K} says so, its press opens the form for one with the name filled in and asks for no passkey, the key pasted there puts ${K} in the wallet, and a sign-in page started anew leaves it in`, async () => {
    // IN THE FIRST BROWSER: the account, and its signing key as text (on the vault's page, after the passkey).
    await toFirstScreen(k.page);
    await signUp(k, K);
    check((await sessionSub(k)) === K, `in the first browser the app's session is ${await sessionSub(k)}`);
    await k.page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${K}`);
    await k.page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    k.log.length = 0;
    // (FROM HERE THE KEY CAN BE ON THE FIRST BROWSER'S PAGE: no picture of that window, and no text of it at a failure.)
    secretOn(k);
    await k.page.locator('#view-manage button:has-text("Export signing key")').first().click({ timeout: T });
    await k.page.waitForSelector("#export:not([hidden]) #export-wif", { timeout: T });
    const key = (await k.page.locator("#export-wif").innerText()).trim();
    // (THE WALK HAS READ THE KEY: said before anything else is done with it, and no line of this process holds it from
    // here, whatever fails. A text too short to be a key is refused there, in the library's words.)
    secretRead(key);
    check(/^[KL][1-9A-HJ-NP-Za-km-z]{51}$/.test(key), "what the vault's page shows in the first browser is not a key in the usual text form");
    const exportAsked = prompts(k).get;
    await k.page.click("#export-done");
    await k.page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    hold(`whether the first browser's page still shows the key once its export is closed (in a frame's text, or in a field)`, await showsSecret(k, key), false, true);
    // (Its log was emptied before the mark was put on: every line since "Export signing key" could be pressed is in it.)
    hold(`whether the first browser's log holds the key, or a piece of it, from before its export was asked for until it is closed (a console line, a page error, a refused request)`, logHoldsSecret(k, key), false, true);
    noSecretOn(k);

    // IN THE SECOND BROWSER, which knows nothing of ${K}: the name; the device has no passkey for it; "Sign in with a
    // key file"; a passkey is made for the visitor on the vault's page; then the key is asked for, and pasted.
    goesOnIn(l);
    const tab = l.page;
    /**
     * An import that did not carry on, in the step's words. What the sign-in page says of an import that failed is the
     * line a person reads, and the one thing of this window a failure here may tell: told only where it does not hold
     * the key.
     */
    const importFailed = async (e) => {
        const said = ((await tab.locator("#acct-notice").innerText({ timeout: 2000 }).catch(() => "")) ?? "").trim();
        throw new Error(`${String(e?.message ?? e).split("\n")[0]}; the sign-in page's notice: ${said.includes(key) ? "(not repeated: it holds the key)" : `"${said}"`}`);
    };
    await toFirstScreen(tab);
    await tab.fill("#start-name", K);
    await buttonSays(tab, "Log in");
    await tab.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await tab.waitForSelector("#cancel:not([hidden])", { timeout: T });
    check(new URL(tab.url()).host === `vault.${root}`, `in the second browser the passkey is asked for at ${new URL(tab.url()).host}`);
    await tab.click("#cancel");
    await tab.click('#below button:has-text("Sign in with a key file")', { timeout: T });
    await until(
        "the form for the key, in the second browser",
        async () => {
            if (await visible(tab, "#import-key")) return true;
            // (The vault's page, where it offers the press for the passkey it is to make.)
            if (new URL(tab.url()).host === `vault.${root}` && (await visible(tab, "#act:not([hidden]):not([disabled])"))) await tab.click("#act").catch(() => {});
            return false;
        },
        60000,
    );
    await tab.fill("#import-for", K);
    // (FROM HERE THE KEY IS ON THE SECOND BROWSER'S PAGE, in its field: no picture of that window, and no text of it at a failure.)
    secretOn(l);
    await tab.fill("#import-key", key).catch(() => {
        throw new Error("the key could not be typed into its field in the second browser");
    });
    await tab.click("#import-go");
    await carryOn(l, K).catch(importFailed);
    hold(`whether the second browser's page still shows the key once ${K} is in the app by it (in a frame's text, or in a field)`, await showsSecret(l, key), false, true);
    // (Its log was never emptied: every line since that browser was made is in it.)
    hold(`whether the second browser's log holds the key, or a piece of it, from before the key was typed until ${K} is in the app by it (a console line, a page error, a refused request)`, logHoldsSecret(l, key), false, true);
    noSecretOn(l);
    check((await sessionSub(l)) === K, `in the second browser, after the key was pasted, the app's session is ${await sessionSub(l)}`);
    const made = prompts(l).create;
    const keptAfterKey = await keptBy(l);

    // USED IN HOME. (What the vault's page asks on the way is answered as a person does, by its one press, and told.)
    l.visited.length = 0;
    await tab.goto(`${HOME}/`).catch(() => undefined);
    const answered = [];
    await until(
        `${K} in Home, in the second browser`,
        async () => {
            const at = new URL(tab.url());
            if (at.host === `home.${root}` && !at.pathname.startsWith("/common/") && (await sessionSub(l, "home")) === K && (await tab.evaluate(() => typeof window.__home?.account === "string").catch(() => false))) return true;
            if (at.host === `vault.${root}` && (await visible(tab, "#act:not([hidden]):not([disabled])"))) {
                const title = ((await tab.textContent("#title", { timeout: 500 }).catch(() => "")) ?? "").trim();
                if (answered.at(-1) !== title) answered.push(title);
                await tab.click("#act").catch(() => {});
            }
            return false;
        },
        90000,
    );
    const toHome = roadOf(l.visited);

    // "SIGN OUT", IN HOME'S MENU, in that tab. (The sign-in page's question on the way out is answered by the press that signs out.)
    const epochBefore = await epochOf(l, K);
    await tab.click("#me", { timeout: T });
    await tab.waitForSelector("#panel-me.open", { timeout: T });
    await tab.locator('#panel-me.open [data-do="sign-out"]:visible').first().click({ timeout: T });
    await until(
        `Home as nobody's in the second browser, after "Sign out" in its menu`,
        async () => {
            if (new URL(tab.url()).host === `home.${root}` && (await tab.evaluate(() => !!window.__home && window.__home.account === null).catch(() => false))) return true;
            if (await visible(tab, "#leave-go")) await tab.click("#leave-go").catch(() => {});
            return false;
        },
        60000,
    );
    hold(`whose session Home's host has in the second browser after "Sign out" in Home's menu`, (await sessionSub(l, "home")) ?? null, null, K);
    const epochAfter = await epochOf(l, K);
    const appAfter = await sessionSub(l);
    const keptAfterSignOut = await keptBy(l);

    // THE WALLET'S OWN ADDRESS, IN THAT BROWSER. From here the device answers no passkey question by itself, nothing
    // is pressed, and no key is pasted.
    const answers = (on) => l.cdp.send("WebAuthn.setAutomaticPresenceSimulation", { authenticatorId: l.authenticatorId, enabled: on });
    /** The wallet's own address is opened in the second browser's tab, and nothing is pressed: where the tab comes to rest (REST_MS, STILL_MS), and whose session the wallet's host has there. */
    const walletOpened = async () => {
        const began = Date.now();
        await tab.goto(`${S}://${wallet}.${root}/`).catch(() => undefined);
        let last = tab.url();
        let movedAt = Date.now();
        for (; ; await tab.waitForTimeout(250)) {
            const now = tab.url();
            if (now !== last) {
                last = now;
                movedAt = Date.now();
            }
            const at = new URL(now);
            const inWallet = at.host === `${wallet}.${root}` && !at.pathname.startsWith("/common/");
            const whose = inWallet ? ((await sessionSub(l, wallet)) ?? null) : null;
            const still = Date.now() - movedAt;
            if (inWallet && whose === K && still > 2000) return { inWallet, as: whose, at: "the wallet", ms: Date.now() - began };
            if (still > STILL_MS || Date.now() - began > REST_MS) return { inWallet, as: whose, at: inWallet ? "the wallet's own page" : `${at.host.split(".")[0]}${at.pathname}`, ms: Date.now() - began };
        }
    };
    await answers(false);
    let rest;
    let asked;
    let names;
    let picture;
    try {
        l.log.length = 0;
        l.visited.length = 0;
        rest = await walletOpened();
        asked = { passkey: prompts(l).get + prompts(l).create, keyForm: await visible(tab, "#import-key") };
        names = ((await tab.locator("body").innerText().catch(() => "")) ?? "").includes(K);
        picture = await snap(l, "wallet-after-sign-out-in-home", { fullPage: false });
    } finally {
        await answers(true).catch(() => {});
    }
    const found = `the tab came to rest after ${rest.ms} ms at ${rest.at}, ${rest.as ? `with ${rest.as}'s session` : "with nobody's session"}, by way of ${roadOf(l.visited)}; passkey questions on the way: ${asked.passkey}; the key's form: ${asked.keyForm ? "shown" : "not shown"}; the page ${names ? "names" : "does not name"} ${K}`;
    // (Said here too, before the line is judged: where the line holds, this is where the tab ended and what asked.)
    console.log(`     after "Sign out" in Home's menu, the wallet's own address opened in the second browser, nothing pressed: ${found}`);
    // HELD (gofractally/psibase#3409): the tab does not end in the wallet as that account without the key being asked for again.
    hold(
        `whether, after "Sign out" in Home's menu in a browser that held ${K} by a key pasted there, the wallet's own address ended in the wallet as ${K} with nothing pressed, no key pasted and no passkey answered (passkey questions on the way: ${asked.passkey}; the key's form: ${asked.keyForm ? "shown" : "not shown"})`,
        rest.inWallet && rest.as === K,
        false,
        true,
    );

    // THE WAY BACK IN IS THE ACCOUNT'S OWN LOG-IN, AND FOR ${K} IN THIS BROWSER THAT IS ITS KEY FILE
    // (gofractally/psibase#3409): it has no passkey here. The sign-in page's accounts are opened for the wallet.
    /** The sign-in page's rows for its accounts, as it draws them: each a button a person reads and presses. */
    const ROWS = "#view-account:not([hidden]) #acct-list button[data-how]";
    /** A SIGN-IN PAGE IS STARTED ANEW in the second browser's tab, its accounts opened for the wallet: the words of each row that names ${K}. */
    const accountsSay = async () => {
        await tab.goto(`${SIGN_IN}?step=account&app=${wallet}&path=/`).catch(() => undefined);
        await tab.waitForSelector(ROWS, { timeout: T }).catch(() => {
            throw new Error("in the second browser the sign-in page shows no row for an account where its accounts were opened for the wallet");
        });
        return (await tab.locator(ROWS).allInnerTexts()).map((says) => says.trim()).filter((says) => says.split(/\s+/).includes(K));
    };
    const rowSaid = await accountsSay();
    hold(`what the sign-in page's accounts offer ${K} in the second browser after "Sign out" in Home's menu (the words of each row that names it)`, rowSaid, [`Log in as ${K} with a key file`], [`Log in as ${K}`]);
    const rowPicture = await snap(l, "accounts-after-sign-out-in-home", { fullPage: false });
    const askedBeforeRow = prompts(l).get + prompts(l).create;
    await tab.locator(ROWS, { hasText: `Log in as ${K} with a key file` }).first().click({ timeout: T });
    await tab.waitForSelector("#view-account:not([hidden]) #import-key", { timeout: T });
    hold(
        `what the press of that row opens in the second browser: whose name is in the form for a key file, and which field the caret is in`,
        { name: await tab.inputValue("#import-for"), caret: await tab.evaluate(() => document.activeElement?.id ?? "") },
        { name: K, caret: "import-key" },
        { name: "", caret: "" },
    );
    hold(`how many passkey questions the press of that row asked in the second browser`, prompts(l).get + prompts(l).create - askedBeforeRow, 0, 1);
    l.visited.length = 0;
    // (FROM HERE THE KEY IS ON THE SECOND BROWSER'S PAGE ONCE MORE, in its field: no picture of that window, and no text of it at a failure.)
    secretOn(l);
    await tab.fill("#import-key", key).catch(() => {
        throw new Error("the key could not be typed into its field in the second browser, the second time");
    });
    await tab.click("#import-go");
    await carryOn(l, K, { host: `${wallet}.${root}` }).catch(importFailed);
    hold(`whether the second browser's page still shows the key once ${K} is in the wallet by it, pasted a second time (in a frame's text, or in a field)`, await showsSecret(l, key), false, true);
    // (Its log was emptied before the wallet's own address was opened, above: every line since then is in it.)
    hold(`whether the second browser's log holds the key, or a piece of it, from before the wallet's own address was opened until ${K} is in the wallet by the key pasted a second time (a console line, a page error, a refused request)`, logHoldsSecret(l, key), false, true);
    noSecretOn(l);
    const backIn = roadOf(l.visited);
    const askedOnTheWayIn = prompts(l).get + prompts(l).create - askedBeforeRow;
    hold(`whose session the wallet's host has in the second browser once the key was pasted in the form that row opened`, (await sessionSub(l, wallet)) ?? null, K, null);

    // A SIGN-IN PAGE STARTED ANEW, ITS ACCOUNTS OPENED FOR THE WALLET; THEN THE WALLET'S OWN ADDRESS ONCE MORE, nothing
    // pressed and no passkey question answered by the device. The log-in ended the sign-out: ${K} is still in.
    const rowAnew = await accountsSay();
    hold(`what the accounts of a sign-in page started anew offer ${K} in the second browser, once it is back in by its key file (the words of each row that names it)`, rowAnew, [`Continue as ${K}`], [`Log in as ${K} with a key file`]);
    await answers(false);
    let again;
    let askedAgain;
    try {
        l.visited.length = 0;
        const askedBefore = prompts(l).get + prompts(l).create;
        again = await walletOpened();
        askedAgain = prompts(l).get + prompts(l).create - askedBefore;
    } finally {
        await answers(true).catch(() => {});
    }
    const foundAgain = `the tab came to rest after ${again.ms} ms at ${again.at}, ${again.as ? `with ${again.as}'s session` : "with nobody's session"}, by way of ${roadOf(l.visited)}; passkey questions on the way: ${askedAgain}`;
    // (Said here too, before the line is judged.)
    console.log(`     back in by the key file, a sign-in page started anew, the wallet's own address opened once more in the second browser, nothing pressed: ${foundAgain}`);
    hold(`where the wallet's own address ends in the second browser, nothing pressed, once ${K} is back in by its key file and a sign-in page was started anew`, { inWallet: again.inWallet, as: again.as }, { inWallet: true, as: K }, { inWallet: false, as: null });
    return `${K} made in a first browser, its signing key exported there (the passkey asked for ${exportAsked} time(s)); in a second browser the key pasted on the sign-in page (passkeys made there: ${made}), in the app as ${K}, the vault keeping there: ${keptAfterKey}; into Home by way of ${toHome}, ${answered.length ? `answering ${answered.map((title) => `"${title}"`).join(", ")}` : "nothing asked"}; "Sign out" in Home's menu: the account's epoch ${epochBefore} -> ${epochAfter}, Home's session nobody's, the app's session ${appAfter ? `${appAfter}'s` : "nobody's"}, the vault keeping: ${keptAfterSignOut}; then the wallet's own address, nothing pressed: ${found}; picture ${picture}; THE WAY BACK IN: the sign-in page's accounts, opened for the wallet, say "${rowSaid.join('", "')}" (picture ${rowPicture}); that row pressed, the form for a key file with ${K} filled in, the key pasted: in the wallet as ${K} by way of ${backIn} (passkey questions from the press on: ${askedOnTheWayIn}); a sign-in page started anew says "${rowAnew.join('", "')}"; the wallet's own address once more, nothing pressed: ${foundAgain}`;
});

await step(a, "in the whole run a passkey was asked for on the vault's host only, and no sign-up left its own session behind", async () => {
    check(promptedAt.length > 0, "no passkey was ever asked for");
    const elsewhere = [...new Set(promptedAt.filter((host) => host !== `vault.${root}`))];
    check(elsewhere.length === 0, `a passkey was asked for at ${elsewhere}`);
    // Each device has one passkey for each account that was made on it
    // and is still its own, and none for a name that never became one.
    for (const [who, names] of [[c, [C]], [d, [D2, F, H]], [f, [F2]], [g, [G]], [h, []]]) {
        const has = (await passkeys(who)).map((k) => k.says).sort();
        const want = names.map(says).sort();
        check(has.join() === want.join(), `${who.label}'s device has passkeys for ${has.join(", ") || "nothing"}, not ${want.join(", ") || "nothing"}`);
    }
    for (const who of people) {
        await who.page.goto(`${S}://supervisor.${root}/common/chainid`);
        const kept = await who.page.evaluate(() => ({
            tab: Object.keys(sessionStorage).filter((k) => k.includes("sign-up")),
            browser: Object.keys(localStorage).filter((k) => k.includes("sign-up")),
        }));
        check(kept.tab.length === 0 && kept.browser.length === 0, `${who.label} still has ${JSON.stringify(kept)}`);
    }
    return `${promptedAt.length} prompts, all at vault.${root}`;
});

// THE CHECKS THAT ARE OPEN (signin-lib.mjs `openEnd`): each that failed as its list says is named in the last line,
// counted apart; one the list names and the walk never reached is said here, and is a failure.
const openAtEnd = openEnd();
console.log(`\n${results.length} passed, ${openAtEnd.failed} failed${openAtEnd.summary}`);
console.log(`accounts: ${A}, ${B}, ${C}; screenshots in ${shots}`);
// THE HOLD LINES, and with PLANTS=1 THE WRONG-EXPECTATION LINES (`hold`, at the top): the walk fails here where a hold
// line was not reached or was made twice, or where a wrong expectation was not red or none was held.
const holdsWell = holdsMade === HOLDS_WHOLE;
console.log(`THE HOLD LINES: ${holdsMade} were made: ${holdsWell ? "as many as a whole walk makes." : `A WHOLE WALK MAKES ${HOLDS_WHOLE}. A LINE THAT HOLDS SOMETHING WAS NOT REACHED, OR ONE WAS MADE TWICE.`}`);
const wrongWell = !PLANTS || (wrong.length > 0 && wrong.every((line) => line.red));
if (PLANTS) console.log(`THE WRONG-EXPECTATION LINES (PLANTS=1): ${wrong.length} were held, each in place of what is right, at its own line:${wrong.map((line) => `\n   ${line.red ? "RED    " : "NOT RED"} ${line.what}`).join("")}\n${wrongWell ? "EVERY WRONG EXPECTATION TURNED ITS LINE RED." : "NOT EVERY WRONG EXPECTATION WAS REACHED AND RED: see above."}`);
await browser.close();
if (openAtEnd.failed || !holdsWell || !wrongWell) process.exit(1);
