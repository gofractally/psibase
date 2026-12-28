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
// THE LOCKED VAULT IS OPENED WITH ITS BACKUP FILE in the browser it is in
// (gofractally/psibase#3461): the page that says "earlier passkey" offers
// the file, the vault's own page takes the file and its password, and the
// new passkey is then given a wrapper of the same vault. THE STEPS OF THAT
// ROAD ARE WRITTEN BY READING AND HAVE NOT BEEN RUN: their labels say so.
// They are the first road's: a backup file saved before the passkey is
// lost, the opening after the recovery, and the new passkey alone after a
// lock. The second road checks the words and opens nothing.
//
// That it is THE SAME VAULT is read here from what the browser keeps of it:
// its check value, written once for a vault and never replaced, is the one
// it had when the file was saved, and it is kept for one passkey more. No
// page of this walk shows a key an app has under the vault; that an app's
// key is the same after the file is held by the vault's own tests.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node passkey-replaced.mjs <port>
//
// (with signin-lib.mjs beside it).
import fs from "node:fs";

import { S, SIGN_IN, T, accounts, app, check, done, newAccount, notice, passkeys, prompts, readableName, record, root, sessionSub, signOutEverywhere, step, toFirstScreen, vaultKeys, visible } from "./signin-lib.mjs";

const VAULT = `${S}://vault.${root}`;
const APP = `${S}://${app}.${root}/`;
const state = async (p, name) => String((await record(p, name))?.state ?? "").toLowerCase();
/** The password of the backup file this walk saves. */
const PASSWORD = "correct horse battery";

/** A backup file of `name`'s vault is saved on the vault's own page, after the passkey. The file's text. */
const saveBackup = async (p, name) => {
    const { page } = p;
    await page.goto(`${VAULT}/?account=${name}`);
    await page.waitForSelector("#show-backup:not([hidden])", { timeout: T });
    await page.click("#show-backup");
    // (The passkey is used on the vault's passkey page; the form is up once the page is come back to.)
    await page.waitForSelector("#backup:not([hidden])", { timeout: T });
    await page.fill("#backup-pass", PASSWORD);
    await page.fill("#backup-pass2", PASSWORD);
    const [download] = await Promise.all([page.waitForEvent("download", { timeout: T }), page.click('#backup button[type="submit"]')]);
    return fs.readFileSync(await download.path(), "utf8");
};
/**
 * What this browser keeps of `name`'s vault, read on the vault's own page: how many passkeys it is wrapped for, and
 * its check value, which is written once for a vault and never replaced (it is compared here and never printed).
 * Nothing where no vault of the account is kept.
 */
const vaultKept = async (p, name) => {
    await p.page.goto(`${VAULT}/?account=${name}`);
    await p.page.waitForSelector("#state:not([hidden])", { timeout: T });
    return p.page.evaluate(async (account) => {
        const db = await new Promise((ok, no) => {
            const r = indexedDB.open("psibase-vault");
            r.onsuccess = () => ok(r.result);
            r.onerror = () => no(r.error);
        });
        try {
            const rows = await new Promise((ok, no) => {
                const q = db.transaction("vaults").objectStore("vaults").getAll();
                q.onsuccess = () => ok(q.result);
                q.onerror = () => no(q.error);
            });
            const vault = rows.find((x) => new RegExp(`^[0-9a-f]{64}:${account}$`).test(String(x.id)));
            return vault && { wrappers: vault.wrappers.length, check: vault.check ? Array.from(vault.check.tag).join(",") : "" };
        } finally {
            db.close();
        }
    }, name);
};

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

/** The backup file of A's vault, and what the browser kept of that vault when the file was saved. */
let backupA = "";
let keptBefore;
await step(a, `WRITTEN BY READING, NOT RUN: a backup file of ${A}'s vault is saved under a password while the passkey the vault was made with is still on the device`, async () => {
    backupA = await saveBackup(a, A);
    const file = JSON.parse(backupA);
    check(file.kind === "psibase-vault-backup" && file.account === A, "what was saved is not a backup file of this account's vault");
    keptBefore = await vaultKept(a, A);
    check(keptBefore?.wrappers === 1 && keptBefore.check !== "", `the vault is kept for ${keptBefore?.wrappers} passkeys${keptBefore?.check ? "" : ", with no check value"}`);
    return `${backupA.length} bytes`;
});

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

await step(a, `WRITTEN BY READING, NOT RUN: the page that says "earlier passkey" offers the vault's backup file; the vault's own page takes the file and its password, refusing a wrong password in words; the new passkey is used, and the person is back in the app with the same vault open, now kept for the new passkey too`, async (page) => {
    await page.goto(`${VAULT}/passkey.html?${new URLSearchParams({ do: "vault", account: A, return: APP })}`);
    await page.waitForFunction(() => document.getElementById("title")?.textContent === "The vault was not opened", null, { timeout: T });
    await page.waitForSelector("#act:not([hidden])", { timeout: T });
    const offer = (await page.locator("#act").innerText()).trim();
    check(offer === "Open it with its backup file", `the page's button reads "${offer}"`);
    await page.click("#act");
    // The vault's own page for the account, with the way back the passkey page was given. Nothing is open on it:
    // the person presses for the file there.
    await page.waitForURL((u) => u.origin === VAULT && u.pathname === "/" && u.searchParams.get("account") === A && u.searchParams.get("return") === APP, { timeout: T });
    await page.waitForFunction(() => document.getElementById("state-text")?.textContent === "Locked", null, { timeout: T });
    await page.waitForSelector("#show-open:not([hidden])", { timeout: T });
    check(!(await visible(page, "#restore")), "the form for the file is up before anything was pressed");
    const button = (await page.locator("#show-open").innerText()).trim();
    check(button === "Open with a backup file…", `the vault's page offers "${button}"`);
    await page.click("#show-open");
    await page.waitForSelector("#restore:not([hidden])", { timeout: T });
    const act = (await page.locator("#restore-act").innerText()).trim();
    const note = (await page.locator("#restore-note").innerText()).trim();
    check(act === "Open the vault", `the form's button reads "${act}"`);
    check(note.includes("which opens the vault from now on") && note.includes("on this page only"), `the form's note reads "${note}"`);
    await page.setInputFiles("#restore-file", { name: `${A}-vault-backup.json`, mimeType: "application/json", buffer: Buffer.from(backupA, "utf8") });
    await page.fill("#restore-pass", "not the password");
    await page.click("#restore-act");
    await page.waitForSelector("#notice:not([hidden])", { timeout: T });
    const refused = (await page.locator("#notice").innerText()).trim();
    check(refused === "The password does not open that backup.", `a wrong password was answered "${refused}"`);
    await page.fill("#restore-pass", PASSWORD);
    await page.click("#restore-act");
    // The new passkey is used on the vault's passkey page, which goes on to where the person was headed.
    await page.waitForURL((u) => u.href.startsWith(APP), { timeout: T });
    const kept = await vaultKept(a, A);
    await page.waitForFunction(() => document.getElementById("state-text")?.textContent === "Unlocked", null, { timeout: T });
    check(kept?.wrappers === 2, `the vault is kept for ${kept?.wrappers} passkeys, not for the lost one and the new one`);
    check(kept.check !== "" && kept.check === keptBefore.check, "the vault that is open is not the one the file was saved from");
    return `kept for ${kept.wrappers} passkeys`;
});

await step(a, `WRITTEN BY READING, NOT RUN: locked again, ${A}'s vault is opened by the new passkey alone, with no file`, async (page) => {
    await lockVault(a, A);
    await page.waitForSelector("#act:not([hidden])", { timeout: T });
    await page.click("#act");
    await page.waitForFunction(() => document.getElementById("state-text")?.textContent === "Unlocked", null, { timeout: T });
    const kept = await vaultKept(a, A);
    check(kept?.wrappers === 2 && kept.check === keptBefore.check, `the vault is kept for ${kept?.wrappers} passkeys${kept?.check === keptBefore.check ? "" : ", and it is another vault"}`);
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

await step(b, `${B}'s vault was made with the passkey that is gone: it is not opened and not replaced, and its page says it was made with an earlier passkey and names its backup file (the file is not given here)`, async (page) => {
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
