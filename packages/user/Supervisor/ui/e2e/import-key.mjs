// An account that is held by a key file, brought to this browser
// (gofractally/psibase#2275, #2334): the key is pasted on the sign-in page,
// handed to `host:crypto` (through host:login and auth-sig's
// import-key) and kept by the vault from then on, where it signs. Then the
// account is changed over to the visitor's passkey.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem \
//   CHAIN_DIR=<chain directory> PSIBASE=<path to the psibase client> \
//   node import-key.mjs <port> [name]
//
// Run from a tree that has signin-lib.mjs beside it and
// ../../../Tokens/ui/e2e/chain-cli.mjs (or name that with CHAIN_CLI): the
// accounts are made and funded from the command line.
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

import { S, SIGN_IN, T, VAULT_OWN, accounts, app, carryOn, check, done, noSecretOn, notice, person, port, prompts, readableName, record, root, secretOn, secretRead, sessionSub, snap, step, toFirstScreen, vaultKeys, vaultPlaceUnder } from "./signin-lib.mjs";

const { findCli } = await import(process.env.CHAIN_CLI ?? new URL("../../../Tokens/ui/e2e/chain-cli.mjs", import.meta.url).href);
const cli = findCli(port);
if (!cli) throw new Error("the command-line client or the chain's socket was not found: set PSIBASE and CHAIN_DIR");

const dir = fs.mkdtempSync(path.join(os.tmpdir(), "import-key-"));
/** An account of `name` held by a new secp256k1 key file, with fuel. */
const heldByKeyFile = (name) => {
    const pair = crypto.generateKeyPairSync("ec", { namedCurve: "secp256k1" });
    const file = path.join(dir, `${name}.pem`);
    fs.writeFileSync(file, pair.privateKey.export({ format: "pem", type: "pkcs8" }), { mode: 0o600 });
    fs.writeFileSync(path.join(dir, `${name}.pub`), pair.publicKey.export({ format: "pem", type: "spki" }));
    cli.run(["create", "-k", path.join(dir, `${name}.pub`), name]);
    cli.fund(name);
    const point = pair.publicKey.export({ format: "der", type: "spki" }).subarray(-65);
    const compressed = Buffer.concat([Buffer.from([2 + (point[64] & 1)]), point.subarray(1, 33)]).toString("hex");
    return { file, pem: fs.readFileSync(file, "utf8"), pair, id: `k1:${compressed}` };
};
const toWif = (pair) => {
    const A58 = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    const payload = Buffer.concat([Buffer.from([0x80]), Buffer.from(pair.privateKey.export({ format: "jwk" }).d, "base64url"), Buffer.from([1])]);
    const sum = crypto.createHash("sha256").update(crypto.createHash("sha256").update(payload).digest()).digest().subarray(0, 4);
    let n = BigInt("0x" + Buffer.concat([payload, sum]).toString("hex"));
    let out = "";
    for (; n > 0n; n /= 58n) out = A58[Number(n % 58n)] + out;
    return out;
};
/** Pushes an ordinary action as `name` with a key file; says whether the chain took it. */
const signsFromFile = (name, file) => {
    const actions = path.join(dir, `${name}-action.json`);
    fs.writeFileSync(actions, JSON.stringify([{ sender: name, service: "tokens", method: "getBalance", data: { token_id: cli.networkToken() || 1, account: name } }]));
    try {
        cli.run(["push", "-s", file, actions]);
        return true;
    } catch {
        return false;
    }
};
const nowherePrivate = async (p) =>
    p.page.evaluate(() => {
        const all = JSON.stringify([Object.entries(localStorage), Object.entries(sessionStorage)]);
        return !all.includes("PRIVATE KEY") && !/"[KL][1-9A-HJ-NP-Za-km-z]{51}"/.test(all);
    });

// (The name is of the readable kind unless one is given: the second argument. Its kind is said, and what the node
// says of the account is held by the account's number whatever the kind: signin-lib.mjs, the accounts' names.)
const K = process.argv[3] ?? readableName("ik1"); // held by a key file, imported on the sign-in page
accounts({ K });
const key = heldByKeyFile(K);
const other = crypto.generateKeyPairSync("ec", { namedCurve: "secp256k1" }).privateKey.export({ format: "pem", type: "pkcs8" });
// THE KEYS THIS WALK TYPES ARE SAID TO THE LIBRARY'S GUARD as soon as they are there (signin-lib.mjs `secretRead`),
// each text that is typed: the account's key in its base58 form and as its file's text, and the key that is nobody's.
// AND THE WINDOW IS MARKED WHILE ONE IS IN THE FORM'S FIELD (`typesKey`): the library takes no picture of a marked
// window and reads none of its text, where a step fails too.
const wif = toWif(key.pair);
for (const text of [wif, key.pem, other]) secretRead(text);
const a = await person("A", true);
/**
 * A KEY IS TYPED INTO THE FORM'S FIELD AND THE FORM'S BUTTON PRESSED, in `p`'s window: the window is marked before
 * the typing, and the mark comes off only once the field is read to be gone or empty (the page empties it at the
 * press). A step that fails in between leaves the mark on.
 */
const typesKey = async (p, text) => {
    secretOn(p);
    await p.page.fill("#import-key", text);
    await p.page.click("#import-go");
    await p.page.waitForFunction(() => !document.getElementById("import-key")?.value, null, { timeout: T });
    noSecretOn(p);
};
const importUrl = `${SIGN_IN}?step=account&intent=import&app=${app}&path=/`;
const acctNotice = async (page) => {
    await page.waitForSelector("#acct-notice:not([hidden])", { timeout: T });
    return (await page.locator("#acct-notice").innerText()).trim();
};
// WHERE THE VAULT KEEPS WHAT (signin-lib.mjs, the places of the vault's key store). A key that is imported is handed
// to the vault BY THE SIGN-IN PAGE, through the vault's frame under that page: as any browser that frame's store is
// the vault's own; where a framed origin's storage is kept apart under each site (the Safari storage mode) it is the
// vault's place under the sign-in pages, and the vault's own pages do not hold the key. The key the account is
// changed over to is the passkey's, made on the vault's OWN page: in the vault's own place in either mode. Each line
// below names the place it expects, and reads every place of the vault's.
const SAFARI = process.env.VAULT_PARTITIONED === "1" && process.env.FRAMES_PARTITIONED === "1";
const IMPORTED_IN = SAFARI ? vaultPlaceUnder("supervisor") : VAULT_OWN;
const everywhere = (p) => vaultKeys(p, { everyPlace: true });

await step(a, `${K} is an account and this device has no passkey for it: the vault's page asks, the visitor has none, and the first screen offers recovery and a key file`, async (page) => {
    await toFirstScreen(page);
    await page.fill("#start-name", K);
    await page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
    await page.click("#btn-create");
    // No passkey on this device: the vault's page says so with a button and a way back.
    await page.waitForSelector("#cancel:not([hidden])", { timeout: T });
    check(new URL(page.url()).host === `vault.${root}`, `the passkey is asked for at ${page.url()}`);
    await page.click("#cancel");
    await page.waitForSelector("#below button", { timeout: T });
    const said = await notice(page);
    const offered = (await page.locator("#below button").allTextContents()).join(" / ");
    check(offered.includes("Recover it") && offered.includes("Sign in with a key file"), `offered: ${offered}`);
    await page.click('#below button:has-text("Sign in with a key file")');
    // A passkey is made for the visitor on the vault's page; then the key is asked for.
    await page.waitForSelector("#import-key", { timeout: 60000 });
    check(prompts(a).create === 1, `passkeys made: ${prompts(a).create}`);
    return `"${said}" offers: ${offered}`;
});

await step(a, "a key that is not the account's is refused, and nothing is kept", async (page) => {
    await page.fill("#import-for", K);
    await typesKey(a, other);
    const said = await acctNotice(page);
    const kept = await everywhere(a);
    check(kept.length === 0, `a place of the vault's keeps a key: ${JSON.stringify(kept)}`);
    check((await sessionSub(a)) === undefined, "somebody was signed in");
    return `"${said}"`;
});

await step(a, `the account's key, pasted as text, signs the browser in as ${K}: the vault keeps the key and signs the login with it, the account is as it was, and the key file still works`, async (page) => {
    await page.goto(importUrl);
    await page.waitForSelector("#import-key", { timeout: T });
    await page.fill("#import-for", K);
    // (The walk's picture of the form is taken BEFORE the key is typed. From the typing until the field is read to be
    // gone or empty the window is marked, `typesKey`: the library takes no picture of it then, of a failed step either.)
    await snap(a, "import");
    await typesKey(a, wif);
    await carryOn(a, K);
    check((await sessionSub(a)) === K, `the app's session is ${await sessionSub(a)}`);
    const r = await record(a, K);
    check(String(r.active.seq) === "0" && String(r.owner.seq) === "0", `the account was changed: ${JSON.stringify(r)}`);
    const kept = await everywhere(a);
    const at = kept.filter((k) => k.id === key.id).map((k) => k.place);
    check(at.join() === IMPORTED_IN, `the key of ${K} is kept in ${at.join(" and ") || "no place of the vault's"}, and a key imported on the sign-in page belongs in ${IMPORTED_IN} and nowhere else: the vault keeps ${JSON.stringify(kept)}`);
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${K}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    check(await nowherePrivate(a), "the private key is in the sign-in page's storage");
    const text = (await page.innerText("#mg-body")).replace(/\s+/g, " ");
    check(text.includes("Imported from a key file") && text.includes("Change it to your passkey"), `the manage step says: ${text.slice(0, 200)}`);
    check(signsFromFile(K, key.file), "the key file stopped working");
    return `in as ${K}; the vault keeps the account's key in ${IMPORTED_IN}, of ${kept.length} key(s) in all its places; the key file still signs`;
});

await step(a, `change it to your passkey: the key file signs once more, as owner, and from then on ${K}'s signing key is the passkey's, kept by the vault for ${K}`, async (page) => {
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${K}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await page.click("text=Change it to your passkey");
    await page.waitForSelector("#import-key", { timeout: T });
    await typesKey(a, key.pem);
    await carryOn(a, K);
    const r = await record(a, K);
    check(String(r.active.seq) === "1", `the signing key was not replaced: ${JSON.stringify(r)}`);
    const kept = await everywhere(a);
    check(kept.some((k) => k.account === K && k.place === VAULT_OWN), `the vault's own pages (${VAULT_OWN}) keep no key for ${K} under its vault: the vault keeps ${JSON.stringify(kept)}`);
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${K}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    const text = (await page.innerText("#mg-body")).replace(/\s+/g, " ");
    check(!text.includes("Imported from a key file"), "the account is still marked as imported");
    // The new signing key signs: entering another app is a login.
    await page.goto(`${SIGN_IN}?step=account&app=explorer&path=/`);
    await page.click(`#acct-list button:has-text("Continue as ${K}")`, { timeout: T });
    await carryOn(a, K, { host: `explorer.${root}` });
    check((await sessionSub(a, "explorer")) === K, `explorer's session is ${await sessionSub(a, "explorer")}`);
    return `signing key number ${r.active.seq}; the passkey's key signs`;
});

fs.rmSync(dir, { recursive: true });
await done(`account: ${K}`);
