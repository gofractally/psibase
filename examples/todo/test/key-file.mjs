// AN ACCOUNT HELD BY A KEY FILE, for a walk on a chain where nobody signs
// up at a page: the chain's administrator makes the account from the
// command line with a public key, and the person signs in at the browser
// with the key file.
//
//   PSIBASE    the psibase command (a build tree's rust/release/psibase)
//   CHAIN_DIR  the node's directory; the command speaks to its `socket`
//   KEYS       where the key files are written (default: keys/ in the
//              directory the walk is run from)
//
// Beside lib.mjs, as browser.mjs is.
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";

import { T, carryOn } from "./lib.mjs";

const psibase = process.env.PSIBASE;
const chain = process.env.CHAIN_DIR;
if (!psibase || !chain) {
    console.error("the walk makes its accounts from the command line: set PSIBASE (the psibase command) and CHAIN_DIR (the node's directory)");
    process.exit(2);
}
const network = process.env.PSIBASE_HOST ?? "psibase.localhost";
const keys = process.env.KEYS ?? "keys";

/**
 * Makes the account `name` with a new secp256k1 key, as the chain's administrator does:
 * `psibase create -k <name>.pub <name>`, over the node's socket. Gives the path of the key file
 * (<name>.pem), which is the person's.
 */
export const accountWithKeyFile = (name) => {
    fs.mkdirSync(keys, { recursive: true });
    const pair = crypto.generateKeyPairSync("ec", { namedCurve: "secp256k1" });
    const file = path.join(keys, `${name}.pem`);
    fs.writeFileSync(file, pair.privateKey.export({ format: "pem", type: "pkcs8" }), { mode: 0o600 });
    const pub = path.join(keys, `${name}.pub`);
    fs.writeFileSync(pub, pair.publicKey.export({ format: "pem", type: "spki" }));
    try {
        execFileSync(psibase, ["create", "-k", pub, name, "-a", `http://${network}/`, "--proxy", `unix:${chain}/socket`], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    } catch (e) {
        throw new Error(`psibase create -k ${pub} ${name}: ${String(e.stderr ?? e.message).trim().split("\n").pop()}`);
    }
    return file;
};

/**
 * Signs `name` in with its key file on the way to `to` (an app's address), as a person does on the
 * network's sign-in page. Ends at `to`'s host, signed in.
 */
export const signInWithKeyFile = async (p, name, file, to) => {
    const { page } = p;
    // Nobody is signed in: an app's address leads to the sign-in page's first screen.
    await page.goto(to);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.fill("#start-name", name);
    await page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
    await page.click("#btn-create");
    // This browser has no passkey for the account: the vault's page says so, with a way back.
    await page.waitForSelector("#cancel:not([hidden])", { timeout: T });
    await page.click("#cancel");
    await page.waitForSelector("#below button", { timeout: T });
    await page.click('#below button:has-text("Sign in with a key file")');
    // A passkey is made for this browser on the vault's page; then the key is asked for.
    await page.waitForSelector("#import-key", { timeout: T });
    await page.fill("#import-for", name);
    await page.fill("#import-key", fs.readFileSync(file, "utf8"));
    // (On a press that fails the key is taken out of the field: a failed step's screenshot does not show it.)
    await page.click("#import-go").catch(async (e) => {
        await page.fill("#import-key", "").catch(() => {});
        throw e;
    });
    const host = new URL(to).host;
    const arrived = async () => {
        const at = new URL(page.url());
        return at.host === host && !at.pathname.startsWith("/common/enter");
    };
    await carryOn(p, name, arrived, 90000);
};
