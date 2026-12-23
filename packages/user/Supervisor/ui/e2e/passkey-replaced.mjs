// An account's passkey is replaced: the account is frozen, its passkey is
// gone, and it is recovered through its recovery partner (the sign-up
// service) with a new passkey (gofractally/psibase#2275, #2334 section 10).
//
// The account's vault in this browser was wrapped for the old passkey:
//   - if the vault is unlocked while the passkey is replaced, the vault's
//     secret is at hand and is wrapped for the new passkey too, which
//     opens the vault from then on;
//   - if it is locked, nothing can read the secret: the vault is left as
//     it is, and its page says that it comes back from its backup file.
// Either way the account signs with its new key.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node passkey-replaced.mjs <port>
//
// (with signin-lib.mjs beside it, and ../../../Tokens/ui/e2e/names.mjs: the kind
// of each of the walk's names is computed).
import { S, SIGN_IN, T, app, check, done, newAccount, notice, passkeys, prompts, record, root, sessionIs, sessionSub, signOutEverywhere, step, toFirstScreen, vaultKeys, visible } from "./signin-lib.mjs";
import { drawnAs, kindOf } from "../../../Tokens/ui/e2e/names.mjs";

// THE WALK'S NAMES ARE OF A KIND THAT IS COMPUTED, NEVER LEFT TO THE DRAW (gofractally/psibase#2718). An account is a
// number. Most names are spelled by their number; a name with NO SHORT NUMBER has a hash for one, and the text of
// that number is `#` and thirteen letters, never the name (Tokens ui/e2e/names.mjs, which asks the tree's own
// codec). This walk is not about such names, and what the sign-in does with one is that issue's:
// an account of that kind was not recovered through the sign-up service (it stayed frozen), and this walk's first
// recovery was red for it.
// About a quarter of the first account's names ("pr", six drawn letters, "1") and five in six of the second's ("pq")
// were of that kind, and the walk was red or green by the draw.
// So every name here is drawn again until its number spells it, and its kind is said in the walk's first lines.
// NAMES=hashed DRAWS THEM ALL WITH NO SHORT NUMBER, ON PURPOSE (names.mjs `drawnAs`): the walk is then about what the
// sign-in does with a long-named account. The default stays a name its number spells.
const drawn = drawnAs();
const A = drawn("pr", "1");
const B = drawn("pq", "1");
console.log(`the walk's names: ${kindOf(A)}; ${kindOf(B)}`);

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

// ------------------------------------------- while the vault is unlocked

const a = await newAccount("A", A);

await step(a, `${A} is frozen, its passkey is lost, and it is recovered with a new passkey while its vault is unlocked: new keys, the account signs, and the vault was wrapped for the new passkey too`, async (page) => {
    await freeze(a, A);
    await losePasskey(a);
    const did = await recover(a, A);
    check(prompts(a).create === 1, `passkeys made: ${prompts(a).create}`);
    const r = await record(a, A);
    check(String(r.state).toLowerCase() === "normal" && String(r.owner.seq) === "1", `${A} is now ${JSON.stringify(r)}`);
    check(await sessionIs(a, A), `the app's session is ${await sessionSub(a)}`);
    const kept = await vaultKeys(a);
    check(kept.length === 1 && kept[0].account === A, `the vault keeps ${JSON.stringify(kept)}`);
    return `did: ${did.join(", ")}; owner key number ${r.owner.seq}`;
});

await step(a, `the new passkey opens ${A}'s vault: locked, then unlocked on the vault's page with the only passkey the device has`, async (page) => {
    check((await passkeys(a)).length === 1, `the device has ${(await passkeys(a)).length} passkeys`);
    await lockVault(a, A);
    a.log.length = 0;
    await page.goto(`${VAULT}/passkey.html?${new URLSearchParams({ do: "vault", account: A, return: APP })}`);
    await page.waitForURL((u) => u.host === `${app}.${root}`, { timeout: T });
    check(prompts(a).get === 1, `the passkey was asked for ${prompts(a).get} times`);
    await page.goto(`${VAULT}/?account=${A}`);
    await page.waitForFunction(() => document.getElementById("state-text")?.textContent === "Unlocked", null, { timeout: T });
    return "unlocked by the new passkey";
});

// --------------------------------------------- while the vault is locked

const b = await newAccount("B", B);

await step(b, `${B} is recovered with a new passkey while its vault is locked: the account signs with its new key all the same`, async () => {
    await freeze(b, B);
    await lockVault(b, B);
    await losePasskey(b);
    await recover(b, B);
    const r = await record(b, B);
    check(String(r.state).toLowerCase() === "normal" && String(r.owner.seq) === "1", `${B} is now ${JSON.stringify(r)}`);
    check(await sessionIs(b, B), `the app's session is ${await sessionSub(b)}`);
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
