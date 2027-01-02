// THE SMOKE WALK OF A WALK'S NEW PERSON (person-by-key.mjs, through signin-lib.mjs `signUp`) ON A CHAIN, with the
// real pages: TWO PEOPLE, each made by the chain's operator with a key file and taken in on the sign-in page.
//
//   A, BY PASSKEY (the device of virtual passkeys this library gives a visitor);
//   B, WITH NO PASSKEY DEVICE OF ANY KIND, by a secret key typed in a passkey's place (the steps of Home ui
//      e2e/secret-key-steps.mjs type it on the vault's page, and hold that page's screen for the key).
//
// OF EACH IT HOLDS: the app's session is the account's; the chain's record counts one change of the signing key and
// none of the owner key (a count: the owner key itself is not compared with the key file's, and the file is not used
// to sign); the vault's own pages keep a key for the account; the owner key's file is there and its owner's alone to
// read. Then the person signs out everywhere and logs in again the same way, and is in again. At the end the key
// files are removed, and none is left.
//
// IT NEEDS THE CHAIN'S OPERATOR (signin-lib.mjs: PSIBASE, CHAIN_DIR; BOOT_KEY where the chain was booted with a
// key), beside what every walk on that library is handed:
//   PSIBASE_HOST=<the network's name> PSIBASE=<the build's psibase> CHAIN_DIR=<the node's folder> \
//   PSIBASE_CA=<the folder of the chain's CA> PLAYWRIGHT_CORE=<a folder that holds node_modules/playwright-core> \
//   node person-by-key.smoke.mjs <port>
// Under client-host-chain.mjs, which makes the chain and hands all of that but the library:
//   node client-host-chain.mjs <build folder> <https port> -- node person-by-key.smoke.mjs {PORT}
//
// No key is printed, and no check of this walk says the key file's place. The secret key is said to the library's
// guard before it is typed. This walk takes no picture of its own; its library takes one of the window a step fails
// in, and none while that window is marked.
import fs from "node:fs";

import { newSecretKey, typeSecretKey } from "../../../Home/ui/e2e/secret-key-steps.mjs";
import { removeKeyFiles } from "./person-by-key.mjs";
import { T, VAULT_OWN, accounts, carryOn, check, done, noSecretOn, person, readableName, record, root, secretOn, secretRead, sessionSub, signOutEverywhere, signUp, step, toFirstScreen, vaultKeys } from "./signin-lib.mjs";

const A = readableName("pk");
const B = readableName("sk");
accounts({ A, B });
/** The owner keys' files, as `signUp` left their places on each person. */
const files = [];
/** What is held of a person the step made. */
const holds = async (p, name) => {
    check((await sessionSub(p)) === name, `the app's session is ${await sessionSub(p)}`);
    const kept = await record(p, name);
    check(String(kept?.active?.seq) === "1" && String(kept?.owner?.seq) === "0", `the chain's record does not count one change of the signing key and none of the owner key: ${JSON.stringify(kept)}`);
    const keys = await vaultKeys(p);
    check(keys.some((key) => key.account === name && key.place === VAULT_OWN), `the vault's own pages (${VAULT_OWN}) keep no key for the account: the vault keeps ${JSON.stringify(keys)}`);
    // (What a look at a file throws names the file's place: it is not repeated.)
    const mode = (file) => {
        try {
            return fs.statSync(file).mode & 0o777;
        } catch {
            return undefined;
        }
    };
    check(typeof p.ownerKeyFile === "string" && mode(p.ownerKeyFile) === 0o600, "the owner key's file is not there, or is not its owner's alone to read");
    files.push(p.ownerKeyFile);
};

const a = await person("A", true);
await step(a, "A, by passkey: made by the operator, taken in by the key file in two rounds, and in; the chain's record counts one change of the signing key and none of the owner key", async (page) => {
    await toFirstScreen(page);
    const did = await signUp(a, A);
    await holds(a, A);
    return `did: ${did.join(", ")}`;
});
await step(a, "A signs out everywhere and logs in again with the passkey", async (page) => {
    await signOutEverywhere(a);
    await toFirstScreen(page);
    await page.fill("#start-name", A);
    await page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
    await page.click("#btn-create");
    const did = await carryOn(a, A);
    check((await sessionSub(a)) === A, `the app's session is ${await sessionSub(a)}`);
    return `did: ${did.join(", ") || "nothing"}`;
});

const b = await person("B", true);
// (NO PASSKEY DEVICE OF ANY KIND: the one this library gave the visitor is taken away.)
await b.cdp.send("WebAuthn.removeVirtualAuthenticator", { authenticatorId: b.authenticatorId });
await b.cdp.send("WebAuthn.disable");
const secret = newSecretKey();
secretRead(secret);
await step(b, "B, with no passkey, by secret key: made by the operator, taken in by the key file in two rounds, and in; the chain's record counts one change of the signing key and none of the owner key", async (page) => {
    await toFirstScreen(page);
    const did = await signUp(b, B, { by: "secret-key", typeSecret: (window) => typeSecretKey(window, root, B, secret) });
    await holds(b, B);
    return `did: ${did.join(", ")}`;
});
await step(b, "B signs out everywhere and logs in again with the secret key", async (page) => {
    await signOutEverywhere(b);
    await toFirstScreen(page);
    await page.fill("#start-name", B);
    secretOn(b);
    await page.click("#start-other");
    await typeSecretKey(page, root, B, secret);
    const did = await carryOn(b, B);
    // (The vault's page, where the key was typed, is left: the window is at the app, and its page is read to have no
    // field for the key that holds anything. Only then is the mark taken off.)
    check(await page.evaluate(() => !document.getElementById("sk-field")?.value), "the window still has a field for the secret key that holds something");
    noSecretOn(b);
    check((await sessionSub(b)) === B, `the app's session is ${await sessionSub(b)}`);
    return `did: ${did.join(", ") || "nothing"}`;
});

await step(a, "the key files are removed at the walk's end, and none is left", async () => {
    removeKeyFiles();
    check(files.length === 2 && files.every((file) => !fs.existsSync(file)), `${files.filter((file) => fs.existsSync(file)).length} of ${files.length} key files are left`);
});
await done();
