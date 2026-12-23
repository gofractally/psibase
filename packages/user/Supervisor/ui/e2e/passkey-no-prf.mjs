// A passkey that gives no secret (no PRF), end to end (gofractally/
// psibase#2275, #2334): it works together with a password the vault makes
// and a password manager keeps. The password is shown, asked for and typed
// on the vault's page only: the sign-in page has no password field at all.
// (The password is 64 random bytes as 128 hex characters, and they are this
// network's root as they are: Vault ui/src/passkey/fallback.ts.)
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node passkey-no-prf.mjs <port>
//
// (with signin-lib.mjs beside it).
import { S, SIGN_IN, T, app, buttonSays, carryOn, check, done, notice, passkeys, person, prompts, rand, record, root, sessionSub, signOutEverywhere, signUp, step, toFirstScreen, vaultKeys } from "./signin-lib.mjs";

const C = `np${rand()}1`;
const VAULT_HOST = `vault.${root}`;
const c = await person("C", false);
/** Where a password field was seen, by host, in the step. */
const passwordFieldsAt = async (page) =>
    page.evaluate(() => (document.querySelector('input[type="password"]') ? location.host : ""));
// OPEN IN THE SAFARI STORAGE MODE (open-lines.mjs; gofractally/psibase#3252): there the first entry into the app
// after the sign-up asks for the password that was shown once a moment before, although the vault's own pages
// hold the account's key. And (gofractally/psibase#3190, TO BE CONFIRMED ON THE PACKS OF #3198, its mend, which
// head does not have): the sign-in page's "Sign out" takes the account's key from the place under the sign-in pages
// and leaves the one in the vault's own pages' place. As any browser nothing is open.
import { held, openOn } from "./signin-lib.mjs";
openOn(
    process.env.VAULT_PARTITIONED === "1" && process.env.FRAMES_PARTITIONED === "1"
        ? {
              "no-password-at-the-first-entry": { issue: "3252", says: [/^the visitor had to: how, (provider-page, )?name, keep-password, to-app, continue, enter-password$/] },
              "signed-out-the-vault-keeps-nothing": { issue: "3190", note: "to be confirmed on the packs of #3198", says: [/^the vault keeps \[\{"place":"psibase-vault","id":"k1:[0-9a-f]{66}","account":"[^"]+"\}\]$/] },
          }
        : {},
);

await step(c, `${C} signs up with a passkey that gives no secret: after the username, the vault's page shows the password once, in a form a password manager saves; the account is made without asking for it again`, async (page) => {
    await toFirstScreen(page);
    check((await passwordFieldsAt(page)) === "", "the first screen has a password field");
    const did = await signUp(c, C);
    // (As sign-in-flow.mjs holds a sign-up: the sign-up service's page, the invite's page for the name, then here the
    // password shown once, and on to the app. A provider with a page of its own adds "provider-page".)
    held("no-password-at-the-first-entry", did.filter((d) => d !== "provider-page").join() === "how,name,keep-password,to-app,continue", `the visitor had to: ${did.join(", ")}`);
    check(c.keepForm.name === C && c.keepForm.readOnly && c.keepForm.autocomplete === "new-password", `the form: ${JSON.stringify(c.keepForm)}`);
    check(/^[0-9a-f]{128}$/.test(c.password ?? ""), "the password is not in the form a manager is told to save");
    check(c.visited.some((u) => new URL(u).host === VAULT_HOST && u.includes("/passkey.html")), "the password was not shown on the vault's page");
    check(prompts(c).create === 1, `passkeys made: ${prompts(c).create}`);
    check((await sessionSub(c)) === C, `the app's session is ${await sessionSub(c)}`);
    check((await record(c, C))?.state?.toLowerCase() === "normal", `${C} is ${JSON.stringify(await record(c, C))}`);
    const kept = await vaultKeys(c);
    check(kept.length === 1 && kept[0].account === C, `the vault keeps ${JSON.stringify(kept)}`);
    return `did: ${did.join(", ")}`;
});

/** From the first screen: the name, Log in, and what the vault's page asks. */
const logIn = async (password) => {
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
    await page.fill("#fb-input", password);
    await page.click('#fb-form button[type="submit"]');
};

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
    await page.click('#fb-form button[type="submit"]');
    await page.waitForFunction(() => (document.getElementById("mg-notice")?.textContent ?? "").includes("Other devices can no longer sign"), null, { timeout: 60000 });
    const r = await record(c, C);
    check(String(r.active.seq) === "1", `the keys are now ${JSON.stringify(r)}`);
    return `signing key number ${r.active.seq}`;
});

await step(c, "a mistyped password is said to be wrong on the vault's page, where it can be put right; a well-formed one that is not this passkey's opens nothing and signs nobody in", async (page) => {
    await signOutEverywhere(c);
    await logIn(c.password.slice(0, -1));
    await page.waitForSelector("#notice:not([hidden])", { timeout: T });
    const mistyped = (await page.locator("#notice").innerText()).trim();
    check(mistyped.includes(`not the password this site made for ${C}`), `the vault's page said: "${mistyped}"`);
    check(new URL(page.url()).host === VAULT_HOST && (await page.locator("#fb-input").isVisible()), "the password screen went away");
    // Another account's password: well formed, and not this passkey's.
    await page.fill("#fb-input", "5a".repeat(64));
    await page.click('#fb-form button[type="submit"]');
    await page.waitForFunction(() => location.host.startsWith("supervisor.") && (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    const wrong = await notice(page);
    check(/password/i.test(wrong) && wrong.includes(C) && !/WIF|check digits|private key/i.test(wrong), `the page said: "${wrong}"`);
    check((await sessionSub(c)) === undefined, `somebody was signed in: ${await sessionSub(c)}`);
    held("signed-out-the-vault-keeps-nothing", (await vaultKeys(c)).length === 0, `the vault keeps ${JSON.stringify(await vaultKeys(c))}`);
    return `"${mistyped}" then "${wrong}"`;
});

await step(c, "the right password signs in again, with the one passkey the account has", async (page) => {
    await logIn(c.password);
    await carryOn(c, C);
    check((await sessionSub(c)) === C, `the app's session is ${await sessionSub(c)}`);
    check((await passkeys(c)).length === 1, `the device has ${(await passkeys(c)).length} passkeys`);
});

await done(`account: ${C}`);
