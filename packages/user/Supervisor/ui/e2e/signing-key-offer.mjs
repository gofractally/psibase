// An account held by a key file whose owner wants to use it with a passkey
// without giving the passkey the owner key (gofractally/psibase#2275): the
// passkey offers a signing key, the owner installs it with the key file
// from the command line, and from then on the passkey signs as the account
// (its signing key kept in the vault) and can take no owner action.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem \
//   CHAIN_DIR=<chain directory> PSIBASE=<path to the psibase client> \
//   node signing-key-offer.mjs <port>
//
// Run from a tree that has signin-lib.mjs beside it and
// ../../../Tokens/ui/e2e/chain-cli.mjs (or name that with CHAIN_CLI).
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

import { SIGN_IN, T, accounts, app, carryOn, check, done, person, port, prompts, readableName, record, sessionSub, snap, step, toFirstScreen, vaultKeys } from "./signin-lib.mjs";

const { findCli } = await import(process.env.CHAIN_CLI ?? new URL("../../../Tokens/ui/e2e/chain-cli.mjs", import.meta.url).href);
const cli = findCli(port);
if (!cli) throw new Error("the command-line client or the chain's socket was not found: set PSIBASE and CHAIN_DIR");

const K = readableName("so1");
accounts({ K });
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "key-offer-"));
const pair = crypto.generateKeyPairSync("ec", { namedCurve: "secp256k1" });
const keyFile = path.join(dir, `${K}.pem`);
fs.writeFileSync(keyFile, pair.privateKey.export({ format: "pem", type: "pkcs8" }), { mode: 0o600 });
fs.writeFileSync(path.join(dir, `${K}.pub`), pair.publicKey.export({ format: "pem", type: "spki" }));
cli.run(["create", "-k", path.join(dir, `${K}.pub`), K]);
cli.fund(K);

const a = await person("A", true);
let offer = "";

await step(a, `${K} is held by a key file; a visitor with no passkey for it asks for it with a new passkey, and is offered a signing key for its owner to install: a file with no private key in it`, async (page) => {
    await toFirstScreen(page);
    await page.fill("#start-name", K);
    await page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
    await page.click("#btn-create");
    await page.waitForSelector("#cancel:not([hidden])", { timeout: T });
    await page.click("#cancel");
    await page.click('#below button:has-text("Recover it")', { timeout: T });
    await page.waitForSelector("text=is controlled by another key", { timeout: 90000 });
    check(prompts(a).create === 1, `passkeys made: ${prompts(a).create}`);
    await snap(a, "key-offer");
    const [download] = await Promise.all([page.waitForEvent("download", { timeout: T }), page.click("#acct-list button >> nth=0")]);
    offer = path.join(dir, download.suggestedFilename());
    await download.saveAs(offer);
    const json = fs.readFileSync(offer, "utf8");
    check(!json.includes("PRIVATE"), "the file holds a private key");
    check((await vaultKeys(a)).length === 0, `the vault keeps a key before the account is the passkey's: ${JSON.stringify(await vaultKeys(a))}`);
    return `${download.suggestedFilename()}; command: ${(await page.textContent(".si-code")).trim().split("\n")[0]}`;
});

await step(a, `the owner sends it with the key file, and the passkey signs in as ${K} with a signing key the vault keeps for it`, async (page) => {
    cli.run(["push", "-s", keyFile, offer]);
    await page.click("text=I've done that");
    await carryOn(a, K);
    check((await sessionSub(a)) === K, `the app's session is ${await sessionSub(a)}`);
    const r = await record(a, K);
    check(String(r.active.seq) === "1" && String(r.owner.seq) === "0", `the keys are ${JSON.stringify(r)}`);
    const kept = await vaultKeys(a);
    check(kept.length === 1 && kept[0].account === K, `the vault keeps ${JSON.stringify(kept)}`);
    return `signing key number ${r.active.seq}, owner key number ${r.owner.seq}`;
});

await step(a, "the passkey cannot take an owner action on it: pausing is refused, and says who can", async (page) => {
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${K}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await page.click('#view-manage .si-tab:has-text("Security")');
    await page.locator('#view-manage button:has-text("Pause this account")').first().click();
    await page.locator('#view-manage button:has-text("click again to confirm")').first().click();
    await page.waitForFunction(() => (document.getElementById("mg-notice")?.textContent ?? "").trim().length > 0 && !document.getElementById("view-manage").hidden, null, { timeout: 60000 });
    const said = (await page.locator("#mg-notice").innerText()).trim();
    check(said.includes("does not hold the owner key"), `the page said: "${said}"`);
    check(String((await record(a, K)).state).toLowerCase() === "normal", "the passkey paused it");
    return `"${said}"`;
});

fs.rmSync(dir, { recursive: true });
await done(`account: ${K}`);
