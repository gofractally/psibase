// An account that is held by a key file, brought to this browser
// (gofractally/psibase#2275, #2334): the key is pasted on the sign-in page,
// handed to `host:crypto` (through host:login and auth-sig's
// import-key) and kept by the vault from then on, where it signs. Then the
// account is changed over to the visitor's passkey.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem \
//   CHAIN_DIR=<chain directory> PSIBASE=<path to the psibase client> \
//   node import-key.mjs <port>
//
// Run from a tree that has signin-lib.mjs beside it and
// ../../../Tokens/ui/e2e/chain-cli.mjs (or name that with CHAIN_CLI): the
// accounts are made and funded from the command line. names.mjs is beside
// chain-cli.mjs (the kind of the walk's name is computed).
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

import { S, SIGN_IN, T, app, carryOn, check, done, notice, person, port, prompts, record, root, sessionIs, sessionSub, snap, step, toFirstScreen, vaultKeys } from "./signin-lib.mjs";

const chainCli = process.env.CHAIN_CLI ?? new URL("../../../Tokens/ui/e2e/chain-cli.mjs", import.meta.url).href;
const { findCli } = await import(chainCli);
// (The kind of an account's name, by the tree's codec: names.mjs, beside chain-cli.mjs, which loads it too. CHAIN_CLI
// is an address or a path.)
const { drawnAs, kindOf } = await import(/^[a-z]+:\/\//.test(chainCli) ? new URL("names.mjs", chainCli).href : path.join(path.dirname(chainCli), "names.mjs"));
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

// THE WALK'S NAMES ARE OF A KIND THAT IS COMPUTED, NEVER LEFT TO THE DRAW (gofractally/psibase#2718). An account is a
// number. Most names are spelled by their number; a name with NO SHORT NUMBER has a hash for one, and the text of
// that number is `#` and thirteen letters, never the name (Tokens ui/e2e/names.mjs, which asks the tree's own
// codec). This walk is not about such names, and what the sign-in does with one is that issue's:
// the session an app is given says the account by its number's text, and this walk's check of who is signed in was
// red for it.
// About half of this walk's names ("ik", six drawn letters, "1") were of that kind, and the walk was red or green by
// the draw.
// So every name here is drawn again until its number spells it, and its kind is said in the walk's first lines.
// NAMES=hashed DRAWS THEM ALL WITH NO SHORT NUMBER, ON PURPOSE (names.mjs `drawnAs`): the walk is then about what the
// sign-in does with a long-named account. The default stays a name its number spells.
const K = drawnAs()("ik", "1"); // held by a key file, imported on the sign-in page
console.log(`the walk's name: ${kindOf(K)}`);
const key = heldByKeyFile(K);
const other = crypto.generateKeyPairSync("ec", { namedCurve: "secp256k1" }).privateKey.export({ format: "pem", type: "pkcs8" });
const a = await person("A", true);
const importUrl = `${SIGN_IN}?step=account&intent=import&app=${app}&path=/`;
const acctNotice = async (page) => {
    await page.waitForSelector("#acct-notice:not([hidden])", { timeout: T });
    return (await page.locator("#acct-notice").innerText()).trim();
};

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
    await page.fill("#import-key", other);
    await page.click("#import-go");
    const said = await acctNotice(page);
    check((await vaultKeys(a)).length === 0, `the vault keeps ${JSON.stringify(await vaultKeys(a))}`);
    check((await sessionSub(a)) === undefined, "somebody was signed in");
    return `"${said}"`;
});

await step(a, `the account's key, pasted as text, signs the browser in as ${K}: the vault keeps the key and signs the login with it, the account is as it was, and the key file still works`, async (page) => {
    await page.goto(importUrl);
    await page.waitForSelector("#import-key", { timeout: T });
    await page.fill("#import-for", K);
    await page.fill("#import-key", toWif(key.pair));
    await snap(a, "import");
    await page.click("#import-go");
    await carryOn(a, K);
    check(await sessionIs(a, K), `the app's session is ${await sessionSub(a)}`);
    const r = await record(a, K);
    check(String(r.active.seq) === "0" && String(r.owner.seq) === "0", `the account was changed: ${JSON.stringify(r)}`);
    const kept = await vaultKeys(a);
    check(kept.some((k) => k.id === key.id), `the vault keeps ${JSON.stringify(kept)}, not the key of ${K}`);
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${K}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    check(await nowherePrivate(a), "the private key is in the sign-in page's storage");
    const text = (await page.innerText("#mg-body")).replace(/\s+/g, " ");
    check(text.includes("Imported from a key file") && text.includes("Change it to your passkey"), `the manage step says: ${text.slice(0, 200)}`);
    check(signsFromFile(K, key.file), "the key file stopped working");
    return `in as ${K}; the vault keeps ${kept.length} key(s); the key file still signs`;
});

await step(a, `change it to your passkey: the key file signs once more, as owner, and from then on ${K}'s signing key is the passkey's, kept by the vault for ${K}`, async (page) => {
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${K}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await page.click("text=Change it to your passkey");
    await page.waitForSelector("#import-key", { timeout: T });
    await page.fill("#import-key", key.pem);
    await page.click("#import-go");
    await carryOn(a, K);
    const r = await record(a, K);
    check(String(r.active.seq) === "1", `the signing key was not replaced: ${JSON.stringify(r)}`);
    const kept = await vaultKeys(a);
    check(kept.some((k) => k.account === K), `the vault keeps no key for ${K} under its vault: ${JSON.stringify(kept)}`);
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${K}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    const text = (await page.innerText("#mg-body")).replace(/\s+/g, " ");
    check(!text.includes("Imported from a key file"), "the account is still marked as imported");
    // The new signing key signs: entering another app is a login.
    await page.goto(`${SIGN_IN}?step=account&app=explorer&path=/`);
    await page.click(`#acct-list button:has-text("Continue as ${K}")`, { timeout: T });
    await carryOn(a, K, { host: `explorer.${root}` });
    check(await sessionIs(a, K, "explorer"), `explorer's session is ${await sessionSub(a, "explorer")}`);
    return `signing key number ${r.active.seq}; the passkey's key signs`;
});

fs.rmSync(dir, { recursive: true });
await done(`account: ${K}`);
