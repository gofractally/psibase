// A passkey that gives no secret (no PRF), end to end (gofractally/
// psibase#2275, #2334): it works together with a password the vault makes
// and a password manager keeps. The password is shown, asked for and typed
// on the vault's page only: the sign-in page has no password field at all.
// (The password is 32 random bytes, written as a secret key is written: 52
// characters, the first K or L, with a check that shows a typo. Everything of
// the person on this network is made from them: Vault ui/src/passkey/fallback.ts.)
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node passkey-no-prf.mjs <port>
//
// (with signin-lib.mjs beside it, and names.mjs as a link: see below).
import { S, SIGN_IN, T, app, buttonSays, carryOn, check, done, notice, passkeys, person, prompts, record, root, sessionSub, signOutEverywhere, signUp, step, toFirstScreen, vaultKeys } from "./signin-lib.mjs";

// (The account's name is drawn of the READABLE kind, as sign-in-flow.mjs draws its names and for its reason: the
// library holds a session's subject against the name's text. Run from a flat copy, names.mjs is beside this AS A LINK
// to the tree's packages/user/Tokens/ui/e2e/names.mjs.)
// THE FILE BESIDE THIS ONE IS TAKEN ONLY WHERE THE TREE'S IS NOT THERE (the import's own code for a module that is
// not found): any other failure of the first import is thrown as it came.
// (A file that names.mjs imports itself, where not found, gives that same code: the one beside is tried then too.)
const { readableName } = await import("../../../Tokens/ui/e2e/names.mjs").catch((e) => {
    if (e?.code !== "ERR_MODULE_NOT_FOUND") throw e;
    return import("./names.mjs");
});
const C = readableName("np1");
const VAULT_HOST = `vault.${root}`;
const c = await person("C", false);
/** Where a password field was seen, by host, in the step. */
const passwordFieldsAt = async (page) =>
    page.evaluate(() => (document.querySelector('input[type="password"]') ? location.host : ""));
// (In the Safari storage mode too: the first entry into the app after the sign-up does not ask for the password that
// was shown once a moment before, since the vault's own page hands its frame under the sign-in pages the account's
// signing key, gofractally/psibase#3252; and after the sign-in page's "Sign out" the vault's own pages' place keeps no
// key of the account either, gofractally/psibase#3190, mended by #3198. No check of this walk is open.)

await step(c, `${C} signs up with a passkey that gives no secret: after the username, the vault's page shows the password once, in a form a password manager saves; the account is made without asking for it again`, async (page) => {
    await toFirstScreen(page);
    check((await passwordFieldsAt(page)) === "", "the first screen has a password field");
    const did = await signUp(c, C);
    // (As sign-in-flow.mjs holds a sign-up: the sign-up service's page, the invite's page for the name, then here the
    // password shown once, and on to the app. A provider with a page of its own adds "provider-page".)
    check(did.filter((d) => d !== "provider-page").join() === "how,name,keep-password,to-app,continue", `the visitor had to: ${did.join(", ")}`);
    check(c.keepForm.name === C && c.keepForm.readOnly && c.keepForm.autocomplete === "new-password", `the form: ${JSON.stringify(c.keepForm)}`);
    check(/^[KL][1-9A-HJ-NP-Za-km-z]{51}$/.test(c.password ?? ""), `the password shown is not 52 characters with K or L first: it has ${(c.password ?? "").length}`);
    check(c.visited.some((u) => new URL(u).host === VAULT_HOST && u.includes("/passkey.html")), "the password was not shown on the vault's page");
    check(prompts(c).create === 1, `passkeys made: ${prompts(c).create}`);
    check((await sessionSub(c)) === C, `the app's session is ${await sessionSub(c)}`);
    check((await record(c, C))?.state?.toLowerCase() === "normal", `${C} is ${JSON.stringify(await record(c, C))}`);
    const kept = await vaultKeys(c);
    check(kept.length === 1 && kept[0].account === C, `the vault keeps ${JSON.stringify(kept)}`);
    return `did: ${did.join(", ")}`;
});

/** From the first screen: the name, Log in, and the vault's page asks for the password. */
const toPassword = async () => {
    const { page } = c;
    await toFirstScreen(page);
    check((await passwordFieldsAt(page)) === "", "the first screen has a password field");
    await page.fill("#start-name", C);
    await buttonSays(page, "Log in");
    c.log.length = 0;
    c.visited.length = 0;
    await page.click("#btn-create");
    await page.waitForSelector("#fb-ask:not([hidden]) #fb-input", { timeout: T });
    check(new URL(page.url()).host === VAULT_HOST, `the password is asked for at ${page.url()}`);
    const named = await page.inputValue("#fb-name");
    check(named === C, `the password screen names "${named}"`);
};
/** The same, and the password typed and sent. */
const logIn = async (password) => {
    await toPassword();
    await c.page.fill("#fb-input", password);
    await c.page.click("#fb-go");
};
/** The password screen's button, and what is said beside it. */
const beside = (page) =>
    page.evaluate(() => {
        const why = document.getElementById("fb-why");
        return { off: document.getElementById("fb-go").getAttribute("aria-disabled") === "true", why: why.getClientRects().length ? why.textContent.trim() : "" };
    });

await step(c, "signed out, on a browser that remembers nothing: the name, the passkey, then its password on the vault's page, and in", async (page) => {
    await signOutEverywhere(c);
    // Nothing of the passkey is remembered on the vault's origin either.
    await page.goto(`${S}://${VAULT_HOST}/common/chainid`);
    await page.evaluate(() => localStorage.clear());
    await logIn(c.password);
    await carryOn(c, C);
    check((await sessionSub(c)) === C, `the app's session is ${await sessionSub(c)}`);
    check(prompts(c).get >= 1 && prompts(c).create === 0, `the passkey: ${JSON.stringify(prompts(c))}`);
    return `prompts: ${JSON.stringify(prompts(c))}`;
});

await step(c, "an owner action (sign out other devices) asks for the passkey and its password on the vault's page, and is carried on from there", async (page) => {
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${C}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    c.log.length = 0;
    c.visited.length = 0;
    await page.locator('#view-manage button:has-text("Sign out other devices")').first().click();
    await page.waitForSelector("#fb-ask:not([hidden]) #fb-input", { timeout: T });
    check(new URL(page.url()).host === VAULT_HOST, `the password is asked for at ${page.url()}`);
    await page.fill("#fb-input", c.password);
    await page.click("#fb-go");
    await page.waitForFunction(() => (document.getElementById("mg-notice")?.textContent ?? "").includes("Other devices can no longer sign"), null, { timeout: 60000 });
    const r = await record(c, C);
    check(String(r.active.seq) === "1", `the keys are now ${JSON.stringify(r)}`);
    return `signing key number ${r.active.seq}`;
});

await step(c, "a mistyped password cannot be sent: the vault's page says what is wrong beside its button, which is off, and it is put right there; a well-formed one that is not this passkey's opens nothing and signs nobody in", async (page) => {
    await signOutEverywhere(c);
    await toPassword();
    const empty = await beside(page);
    check(empty.off && empty.why === "", `before a password is typed, the button is ${empty.off ? "off" : "on"} and beside it: "${empty.why}"`);
    // One character lost in a copy.
    await page.fill("#fb-input", c.password.slice(0, -1));
    const short = await beside(page);
    check(short.off && short.why === "Too short: 51 of 52 characters.", `with a character lost, the button is ${short.off ? "off" : "on"} and beside it: "${short.why}"`);
    // One character that is another.
    await page.fill("#fb-input", c.password.slice(0, 30) + (c.password[30] === "2" ? "3" : "2") + c.password.slice(31));
    const typo = await beside(page);
    const mistyped = typo.why;
    check(typo.off && mistyped === `There is a typo in this password. Check the entry for ${C} in your password manager.`, `with a character changed, the button is ${typo.off ? "off" : "on"} and beside it: "${mistyped}"`);
    check(!/WIF|check digits|private key/i.test(`${short.why} ${mistyped}`), `the vault's page said: "${short.why}" and "${mistyped}"`);
    check(new URL(page.url()).host === VAULT_HOST && (await page.locator("#fb-input").isVisible()), "the password screen went away");
    // Another account's password: well formed, and not this passkey's.
    await page.fill("#fb-input", process.env.OTHER_PASSWORD ?? "KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn");
    const other = await beside(page);
    check(!other.off && other.why === "", `with a whole password that is another's, the button is ${other.off ? "off" : "on"} and beside it: "${other.why}"`);
    await page.click("#fb-go");
    await page.waitForFunction(() => location.host.startsWith("supervisor.") && (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    const wrong = await notice(page);
    check(/password/i.test(wrong) && wrong.includes(C) && !/WIF|check digits|private key/i.test(wrong), `the page said: "${wrong}"`);
    check((await sessionSub(c)) === undefined, `somebody was signed in: ${await sessionSub(c)}`);
    check((await vaultKeys(c)).length === 0, `the vault keeps ${JSON.stringify(await vaultKeys(c))}`);
    return `"${mistyped}" then "${wrong}"`;
});

await step(c, "the right password signs in again, with the one passkey the account has", async (page) => {
    await logIn(c.password);
    await carryOn(c, C);
    check((await sessionSub(c)) === C, `the app's session is ${await sessionSub(c)}`);
    check((await passkeys(c)).length === 1, `the device has ${(await passkeys(c)).length} passkeys`);
});

await done(`account: ${C}`);
