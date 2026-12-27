// An account's passkey is replaced: the account is frozen, its passkey is
// gone, and it is recovered through its recovery partner (the sign-up
// service) with a new passkey (gofractally/psibase#2275, #2334 section 10).
//
// The account's vault in this browser was wrapped for the old passkey, and
// a passkey that is lost takes the vault with it (#2334, sections 8 to 10):
// the account is recovered, its vault is not.
//   - Signing out of the browser locks the vault, as its holder's Lock does
//     (gofractally/psibase#3453). So when the new passkey comes the vault
//     is locked, whichever of the two closed it: nothing can read its
//     secret, the vault is left as it is, the new passkey is given nothing
//     of it, and its page says that it was made with an earlier passkey.
//   - A vault takes a new passkey only while it is unlocked (section 10: by
//     the old passkey). That road, a passkey replaced with no sign-out, is
//     NOT WALKED HERE.
// Either way the account signs with its new key.
//
// (The page's words name the backup file. Opening a locked vault from its
// backup file is not built in the browser the vault is in,
// gofractally/psibase#3461: the walk checks the words and restores nothing.)
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node passkey-replaced.mjs <port>
//
// (with signin-lib.mjs beside it).
import { S, SIGN_IN, T, accounts, app, check, done, newAccount, notice, passkeys, prompts, readableName, record, root, sessionSub, signOutEverywhere, step, toFirstScreen, vaultKeys, visible } from "./signin-lib.mjs";

const VAULT = `${S}://vault.${root}`;
const APP = `${S}://${app}.${root}/`;
const state = async (p, name) => String((await record(p, name))?.state ?? "").toLowerCase();

/** Freezes `name` from the manage step, with its passkey. */
const freeze = async (p, name) => {
    const { page } = p;
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${name}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await page.click('#view-manage .si-tab:has-text("Security")');
    await page.locator('#view-manage button:has-text("Freeze this account")').first().click();
    await page.locator('#view-manage button:has-text("click again to confirm")').first().click();
    await page.waitForFunction(() => (document.getElementById("mg-notice")?.textContent ?? "").includes("is frozen"), null, { timeout: 60000 });
    check((await state(p, name)) === "frozen", `${name} is ${await state(p, name)}`);
};
const lockVault = async (p, name) => {
    await p.page.goto(`${VAULT}/?account=${name}`);
    await p.page.waitForSelector("#lock:not([hidden])", { timeout: T });
    await p.page.click("#lock");
    await p.page.waitForFunction(() => document.getElementById("state-text")?.textContent === "Locked", null, { timeout: T });
};
/** The passkey is lost: it leaves the device, and the browser is signed out. */
const losePasskey = async (p) => {
    await signOutEverywhere(p);
    for (const c of await passkeys(p)) await p.cdp.send("WebAuthn.removeCredential", { authenticatorId: p.authenticatorId, credentialId: c.credentialId });
};
/** From the first screen: the name, no passkey, "Recover it", a new passkey, the provider, and in. */
const recover = async (p, name) => {
    const { page } = p;
    await toFirstScreen(page);
    await page.fill("#start-name", name);
    await page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
    await page.click("#btn-create");
    // The vault's page asks for the passkey; the device has none.
    await page.waitForSelector("#cancel:not([hidden])", { timeout: T });
    await page.click("#cancel");
    await page.waitForSelector('#below button:has-text("Recover it")', { timeout: T });
    p.log.length = 0;
    await page.click('#below button:has-text("Recover it")');
    const did = new Set();
    for (const end = Date.now() + 120000; ; ) {
        if (Date.now() > end) throw new Error(`${name} was not recovered; did: ${[...did].join(", ")}; the page says: ${(await page.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 300)}`);
        const at = new URL(page.url());
        if (at.host === `${app}.${root}` && !(await visible(page, "#signin"))) break;
        if (!did.has("provider") && (await visible(page, "#acct-providers button"))) {
            did.add("provider");
            await page.click("#acct-providers button >> nth=0");
        } else if (!did.has("provider-page") && (await visible(page, "#login"))) {
            did.add("provider-page");
            await page.fill("#login", name);
            await page.click("#approve");
        }
        await page.waitForTimeout(300);
    }
    return [...did];
};

// ------------------- the vault left unlocked: the sign-out is what locks it

const A = readableName("pr1");
accounts({ A });
const a = await newAccount("A", A);

await step(a, `${A} is frozen, its passkey is lost (the browser is signed out, which locks its vault), and it is recovered with a new passkey: new keys, and the account signs with its new key`, async () => {
    await freeze(a, A);
    await losePasskey(a);
    const did = await recover(a, A);
    check(prompts(a).create === 1, `passkeys made: ${prompts(a).create}`);
    const r = await record(a, A);
    check(String(r.state).toLowerCase() === "normal" && String(r.owner.seq) === "1", `${A} is now ${JSON.stringify(r)}`);
    check((await sessionSub(a)) === A, `the app's session is ${await sessionSub(a)}`);
    const kept = await vaultKeys(a);
    check(kept.length === 1 && kept[0].account === A, `the vault keeps ${JSON.stringify(kept)}`);
    return `did: ${did.join(", ")}; owner key number ${r.owner.seq}`;
});

await step(a, `${A}'s vault was made with the passkey that is gone, and the sign-out locked it: it is not opened and not replaced, the only passkey the device has is given nothing of it, and its page says it was made with an earlier passkey`, async (page) => {
    check((await passkeys(a)).length === 1, `the device has ${(await passkeys(a)).length} passkeys`);
    a.log.length = 0;
    await page.goto(`${VAULT}/passkey.html?${new URLSearchParams({ do: "vault", account: A, return: APP })}`);
    await page.waitForFunction(() => document.getElementById("title")?.textContent === "The vault was not opened", null, { timeout: T });
    const said = (await page.locator("#lede").innerText()).trim();
    check(said.includes("earlier passkey") && said.includes("backup file"), `the vault's page says: "${said}"`);
    await page.goto(`${VAULT}/?account=${A}`);
    await page.waitForFunction(() => document.getElementById("state-text")?.textContent === "Locked", null, { timeout: T });
    return `"${said}"`;
});

// ------------------------ the vault locked by its holder before the sign-out

const B = readableName("pq1");
accounts({ B });
const b = await newAccount("B", B);

await step(b, `${B} is recovered with a new passkey while its vault is locked: the account signs with its new key all the same`, async () => {
    await freeze(b, B);
    await lockVault(b, B);
    await losePasskey(b);
    await recover(b, B);
    const r = await record(b, B);
    check(String(r.state).toLowerCase() === "normal" && String(r.owner.seq) === "1", `${B} is now ${JSON.stringify(r)}`);
    check((await sessionSub(b)) === B, `the app's session is ${await sessionSub(b)}`);
    return `owner key number ${r.owner.seq}`;
});

await step(b, `${B}'s vault was made with the passkey that is gone: it is not opened and not replaced, and its page says it comes back from its backup file`, async (page) => {
    b.log.length = 0;
    await page.goto(`${VAULT}/passkey.html?${new URLSearchParams({ do: "vault", account: B, return: APP })}`);
    await page.waitForFunction(() => document.getElementById("title")?.textContent === "The vault was not opened", null, { timeout: T });
    const said = (await page.locator("#lede").innerText()).trim();
    check(said.includes("earlier passkey") && said.includes("backup file"), `the vault's page says: "${said}"`);
    await page.goto(`${VAULT}/?account=${B}`);
    await page.waitForFunction(() => document.getElementById("state-text")?.textContent === "Locked", null, { timeout: T });
    return `"${said}"`;
});

await done(`accounts: ${A}, ${B}`);
