// An account's keys after sign-in, end to end in a browser (gofractally/
// psibase#2334): the owner actions of the manage step, which ask for the
// passkey on the vault's page and are carried on when the visitor is back;
// the signing key shown on the vault's page and used by the command-line
// client; what a sign-out leaves in the vault's key store; and a signature
// with a key the caller passes.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem \
//   CHAIN_DIR=<chain directory> PSIBASE=<path to the psibase client> \
//   node manage-keys.mjs <port>
//
// (with signin-lib.mjs beside it). Without CHAIN_DIR and PSIBASE the
// command-line check is skipped, and the run says so.
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

import {
    S,
    SIGN_IN,
    T,
    app,
    buttonSays,
    carryOn,
    check,
    done,
    newAccount,
    prompts,
    rand,
    record,
    root,
    sessionSub,
    signOutEverywhere,
    step,
    vaultKeys,
    visible,
    welcome,
} from "./signin-lib.mjs";

const A = `ma${rand()}1`;
const B = `mb${rand()}1`;
const a = await newAccount("A", A);

const manage = async (page, name) => {
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${name}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
};
const mgNotice = async (page, includes) => {
    await page.waitForFunction(
        (want) => (document.getElementById("mg-notice")?.textContent ?? "").includes(want) && !document.getElementById("view-manage").hidden,
        includes,
        { timeout: 60000 },
    );
    return (await page.locator("#mg-notice").innerText()).trim();
};
/** Clicks one of the manage step's actions; the ones that can do harm take a second click. */
const act = async (page, label, twice = false) => {
    const button = page.locator(`#view-manage button:has-text("${label}")`).first();
    await button.click({ timeout: T });
    if (twice) await page.locator('#view-manage button:has-text("click again to confirm")').first().click({ timeout: T });
};
const security = (page) => page.click('#view-manage .si-tab:has-text("Security")');
/** How often the visitor was on the vault's passkey page in this step, and the one prompt made there. */
const hopped = (p) => ({
    hops: p.visited.filter((u) => u.includes("/passkey.html")).length,
    ...prompts(p),
});
const state = async (p, name) => String((await record(p, name))?.state ?? "").toLowerCase();
/**
 * The sign-up service, as an account's recovery partner, is asked for
 * something: the visitor signs in with the provider as they did when they
 * made the account, and `settled` says when the chain shows the result.
 */
const throughProvider = async (p, name, settled) => {
    const { page } = p;
    const did = new Set();
    for (const end = Date.now() + 120000; ; ) {
        if (Date.now() > end) throw new Error(`the sign-up service did not act; did: ${[...did].join(", ")}; the page says: ${(await page.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 300)}`);
        if (await settled()) return [...did];
        if (!did.has("provider") && (await visible(page, "#acct-providers button"))) {
            did.add("provider");
            await page.click("#acct-providers button >> nth=0");
        } else if (!did.has("provider-page") && (await visible(page, "#login"))) {
            did.add("provider-page");
            await page.fill("#login", name);
            await page.click("#approve");
        }
        await page.waitForTimeout(400);
    }
};

await step(a, `sign out other devices: ${A}'s signing key is replaced after one use of the passkey on the vault's page, with nothing chosen twice; the vault keeps the new key and no other, and it signs`, async (page) => {
    const before = await vaultKeys(a);
    check(before.length === 1 && before[0].account === A, `before: the vault keeps ${JSON.stringify(before)}`);
    await manage(page, A);
    a.log.length = 0;
    a.visited.length = 0;
    await act(page, "Sign out other devices");
    const said = await mgNotice(page, "Other devices can no longer sign");
    const did = hopped(a);
    check(did.hops === 1 && did.get === 1 && did.create === 0, `the passkey: ${JSON.stringify(did)}`);
    const r = await record(a, A);
    check(String(r.active.seq) === "1" && String(r.owner.seq) === "0", `the keys are now ${JSON.stringify(r)}`);
    const after = await vaultKeys(a);
    check(after.length === 1 && after[0].account === A && after[0].id !== before[0].id, `after: the vault keeps ${JSON.stringify(after)}`);
    // The new key signs: entering another app is a login it signs.
    await page.goto(`${SIGN_IN}?step=account&app=chainmail&path=/`);
    await page.click(`#acct-list button:has-text("Continue as ${A}")`, { timeout: T });
    await carryOn(a, A, { host: `chainmail.${root}` });
    check((await sessionSub(a, "chainmail")) === A, `chainmail's session is ${await sessionSub(a, "chainmail")}`);
    return `"${said}"; signing key number ${r.active.seq}`;
});

const cli = process.env.PSIBASE && process.env.CHAIN_DIR
    ? (...args) =>
          execFileSync(process.env.PSIBASE, [...args, "-a", `http://${root.replace(/:\d+$/, "")}/`, "--proxy", `unix:${process.env.CHAIN_DIR}/socket`], {
              encoding: "utf8",
              stdio: ["ignore", "pipe", "pipe"],
          })
    : undefined;

await step(a, `export signing key: shown on the vault's page after the passkey, as text and as a key file, and nowhere else; the command-line client signs as ${A} with either`, async (page) => {
    await manage(page, A);
    a.log.length = 0;
    await act(page, "Export signing key");
    await page.waitForSelector("#export:not([hidden]) #export-wif", { timeout: T });
    const at = new URL(page.url());
    check(at.host === `vault.${root}` && at.pathname === "/passkey.html", `the key is shown at ${page.url()}`);
    check(prompts(a).get === 1, `the passkey was asked for ${prompts(a).get} times`);
    const wif = (await page.locator("#export-wif").innerText()).trim();
    check(/^[KL][1-9A-HJ-NP-Za-km-z]{51}$/.test(wif), "what is shown is not a key in the usual text form");
    const [download] = await Promise.all([page.waitForEvent("download", { timeout: T }), page.click("#export-download")]);
    check(download.suggestedFilename() === `${A}.active.pem`, `the file is called ${download.suggestedFilename()}`);
    const pem = fs.readFileSync(await download.path(), "utf8");
    check(pem.includes("BEGIN PRIVATE KEY"), "the file is not a private key file");
    const said = (await page.locator("#export-warn").innerText()).trim();
    check(said.includes(`act as ${A}`) && said.includes("number 1"), `the page says: "${said}"`);
    await page.click("#export-done");
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    check(!(await page.content()).includes(wif), "the key is on the manage page");
    // The key is the account's signing key on the chain: the command-line
    // client pushes an action as the account with it.
    if (!cli) return "shown and downloaded; the command-line check was skipped (set PSIBASE and CHAIN_DIR)";
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "export-key-"));
    const actions = path.join(dir, "actions.json");
    // An ordinary action, sent by the account: the chain takes it only with the account's signature.
    const token = Number(fs.readFileSync(path.join(process.env.CHAIN_DIR, "psi-token"), "utf8").trim() || 1);
    fs.writeFileSync(actions, JSON.stringify([{ sender: A, service: "tokens2", method: "getBalance", data: { token_id: token, account: A } }]));
    const keyFile = path.join(dir, `${A}.active.pem`);
    fs.writeFileSync(keyFile, pem, { mode: 0o600 });
    const wifFile = path.join(dir, `${A}.active.wif`);
    fs.writeFileSync(wifFile, wif + "\n", { mode: 0o600 });
    const push = (key) => {
        try {
            return { ok: true, out: cli("push", "-s", key, actions) };
        } catch (e) {
            const said = String(e.stderr ?? "") + String(e.stdout ?? "") || String(e.message);
            return { ok: false, out: said.split("\n").filter((l) => /abort|error|invalid|refus/i.test(l)).join(" | ") || said };
        }
    };
    const withPem = push(keyFile);
    check(withPem.ok, `the client could not sign with the key file: ${withPem.out.slice(-300)}`);
    const withWif = push(wifFile);
    check(withWif.ok, `the client could not sign with the key text: ${withWif.out.slice(-300)}`);
    // And not with some other key.
    const other = crypto.generateKeyPairSync("ec", { namedCurve: "secp256k1" }).privateKey.export({ format: "pem", type: "pkcs8" });
    const otherFile = path.join(dir, "other.pem");
    fs.writeFileSync(otherFile, other, { mode: 0o600 });
    check(!push(otherFile).ok, "the client's action went through with a key that is not the account's");
    fs.rmSync(keyFile);
    fs.rmSync(wifFile);
    fs.rmSync(otherFile);
    fs.rmSync(actions);
    fs.rmdirSync(dir);
    return "shown, downloaded, and used by the command-line client as a key file and as text; another key is refused";
});

await step(a, `pause, and the sign-up service, ${A}'s recovery partner, ends it after a provider sign-in: ${A} is in use again and signs`, async (page) => {
    await manage(page, A);
    await security(page);
    a.log.length = 0;
    a.visited.length = 0;
    await act(page, "Pause this account", true);
    await mgNotice(page, "is paused");
    check((await state(a, A)) === "paused", `${A} is ${await state(a, A)}`);
    check(hopped(a).narrowed === 1, `the passkey asked for was not ${A}'s own: ${JSON.stringify(hopped(a))}`);
    await act(page, "End the pause now");
    const did = await throughProvider(a, A, async () => (await state(a, A)) === "normal");
    await carryOn(a, A);
    check((await sessionSub(a)) === A, `the app's session is ${await sessionSub(a)}`);
    return `did: ${did.join(", ")}`;
});

await step(a, `${B} is created by ${A}, to have an account with a recovery partner of the visitor's own`, async (page) => {
    await page.goto(`${SIGN_IN}?step=account&intent=new&app=${app}&path=/`);
    await welcome(page);
    await page.fill("#start-name", B);
    await buttonSays(page, "Sign up");
    await page.click("#btn-create");
    await carryOn(a, B, { creator: A });
    check((await record(a, B))?.partner === A, `${B}'s partner is ${(await record(a, B))?.partner}`);
});

await step(a, `pause: chosen and confirmed once, the passkey used on the vault's page, and ${B} is paused when the visitor is back`, async (page) => {
    await manage(page, B);
    await security(page);
    a.log.length = 0;
    a.visited.length = 0;
    await act(page, "Pause this account", true);
    const said = await mgNotice(page, "is paused");
    const did = hopped(a);
    check(did.hops === 1 && did.get === 1, `the passkey: ${JSON.stringify(did)}`);
    check((await state(a, B)) === "paused", `${B} is ${await state(a, B)}`);
    return `"${said}"`;
});

await step(a, `freeze: carried through the vault's page, and the paused ${B} is frozen`, async (page) => {
    await manage(page, B);
    a.log.length = 0;
    a.visited.length = 0;
    await act(page, "Freeze this account", true);
    const said = await mgNotice(page, "is frozen");
    const did = hopped(a);
    check(did.hops === 1 && did.get === 1, `the passkey: ${JSON.stringify(did)}`);
    check((await state(a, B)) === "frozen", `${B} is ${await state(a, B)}`);
    return `"${said}"`;
});

await step(a, `send new keys to the recovery partner: carried through the vault's page the same way, for the frozen ${B}`, async (page) => {
    await manage(page, B);
    a.log.length = 0;
    a.visited.length = 0;
    await act(page, "Send new keys to the recovery partner");
    const said = await mgNotice(page, "Sent.");
    const did = hopped(a);
    check(did.hops === 1 && did.get === 1, `the passkey: ${JSON.stringify(did)}`);
    return `"${said}"`;
});

await step(a, `change recovery partner: the name typed is carried through the vault's page, and ${A} waits for its present partner`, async (page) => {
    await manage(page, A);
    await security(page);
    a.log.length = 0;
    a.visited.length = 0;
    await page.fill('#view-manage input[placeholder="new partner\'s account"]', B);
    await page.click('#view-manage button:has-text("Change recovery partner")');
    const said = await mgNotice(page, "Requested.");
    const did = hopped(a);
    check(did.hops === 1 && did.get === 1, `the passkey: ${JSON.stringify(did)}`);
    check((await state(a, A)) === "paused", `${A} is ${await state(a, A)}`);
    return `"${said}"`;
});

await step(a, `the sign-up service, still ${A}'s partner, approves the change after a provider sign-in: ${B} is ${A}'s recovery partner`, async (page) => {
    await manage(page, A);
    await act(page, "Approve now");
    const did = await throughProvider(a, A, async () => (await record(a, A))?.partner === B);
    return `did: ${did.join(", ")}; partner ${(await record(a, A)).partner}`;
});

await step(a, "a signature with a key the caller passes (sign-explicit) is made for it and is valid; nothing of the key is kept", async (page) => {
    const kept = (await vaultKeys(a)).length;
    await page.goto(`${S}://supervisor.${root}/common/chainid`);
    const pair = crypto.generateKeyPairSync("ec", { namedCurve: "prime256v1" });
    const message = crypto.randomBytes(40);
    const digest = [...crypto.createHash("sha256").update(message).digest()];
    const der = [...pair.privateKey.export({ format: "der", type: "pkcs8" })];
    const signature = await page.evaluate(
        async ([digest, der]) => {
            const { getSupervisor } = await import("/common/common-lib.js");
            const out = await getSupervisor().functionCall({
                service: "auth-sig",
                plugin: "plugin",
                intf: "keyvault",
                method: "signExplicit",
                params: [Uint8Array.from(digest), Uint8Array.from(der)],
            });
            return [...out];
        },
        [digest, der],
    );
    check(signature.length === 64, `the signature is ${signature.length} bytes`);
    check(crypto.verify("sha256", message, { key: pair.publicKey, dsaEncoding: "ieee-p1363" }, Buffer.from(signature)), "the signature is not valid for the key");
    check((await vaultKeys(a)).length === kept, "the key was kept");
});

await step(a, "signing out of the browser removes every key the vault kept for its accounts", async () => {
    const before = await vaultKeys(a);
    check(before.length >= 1, "the vault kept no key before the sign-out");
    await signOutEverywhere(a);
    const left = await vaultKeys(a);
    check(left.length === 0, `the vault still keeps ${JSON.stringify(left)}`);
    return `${before.length} key(s) before, none after`;
});

await done(`accounts: ${A}, ${B}`);
