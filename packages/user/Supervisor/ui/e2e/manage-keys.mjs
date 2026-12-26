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
// command-line check is skipped, and the run says so. (Supervisor ui e2e
// production-signed-log.mjs hands both to the walk it starts. The client
// first signs in as the account with the exported key file, `psibase
// login`: a node that asks its visitors to sign in answers the client's own
// questions to nobody else. It reaches the node through its socket, never
// by plain http on a port.)
// The Tokens suite's welcome.mjs and groups.mjs are beside it too, or their
// directory is named with TOKENS_E2E: the account that sends a transfer is
// first seen to have the sign-up's gift as its own, in the wallet.
//
// ONE CHECK IS OPEN (open-lines.mjs; gofractally/psibase#2905): a transfer
// pressed in a browser whose vault keeps a key that was replaced elsewhere
// leads the person nowhere. The step that holds it says what it saw and goes
// on; the step after it, which does the transfer again once the person was
// led through the passkey, is then NOT RUN, and says so in a line.
//
// LAST_STEP=<n>: the walk ends after its step n has passed (its steps are
// counted from 1 in the order they are run; a step that is not run is not
// counted), as it ends after its last, and says in a line that it was
// stopped there: no step after it is run, and none of them is counted as
// passed.
// TERMINAL=0: the two steps that hand a key to a terminal are NOT WALKED, and
// each says so in a line. They are walked against the terminal client's own
// listener (CLPSI: the built clpsi), which not every run has. Every other
// step is walked as it is: a line that says which of an account's keys a
// vault keeps says the number the chain had for that key, read by the walk,
// with those two steps and without them.
// PLAYWRIGHT_CORE and PSIBASE_CA: as signin-lib.mjs takes them.
import { execFileSync, spawn } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";

import {
    S,
    SIGN_IN,
    T,
    accounts,
    app,
    browser,
    buttonSays,
    carryOn,
    chainId,
    check,
    done,
    equip,
    goesOnIn,
    held,
    newAccount,
    openOn,
    passkeys,
    person,
    prompts,
    readableName,
    record,
    root,
    sessionSub,
    signOutEverywhere,
    signUp,
    snap,
    spelled,
    step as oneStep,
    vaultKeys,
    visible,
    wallet,
    welcome,
} from "./signin-lib.mjs";
import { giftInList, refusedForSignature } from "./manage-keys-decide.mjs";

/** The step the walk ends after (LAST_STEP); undefined: its last. */
const lastStep = process.env.LAST_STEP === undefined ? undefined : Number(process.env.LAST_STEP);
if (lastStep !== undefined && !(Number.isInteger(lastStep) && lastStep >= 1)) {
    console.error(`manage-keys.mjs: LAST_STEP is ${JSON.stringify(process.env.LAST_STEP)}: it is the number of the step the walk ends after, 1 or more. No step was run.`);
    await browser.close();
    process.exit(2);
}
/** How many of the walk's steps have passed. */
let passed = 0;
/**
 * One step of the walk (signin-lib.mjs's `step`: a step that fails ends the run there). After the step LAST_STEP
 * names the walk ends as it does after its last, and says that it was stopped: what comes after is not run.
 */
const step = async (p, label, fn) => {
    await oneStep(p, label, fn);
    passed += 1;
    if (passed !== lastStep) return;
    await done(`stopped after step ${lastStep} by LAST_STEP: EVERY STEP AFTER IT WAS NOT RUN.`);
    process.exit(0);
};

const tokensE2e = process.env.TOKENS_E2E ?? new URL("./", import.meta.url).href;
const { NETWORK_TOKEN, WELCOME, giftIsOwn } = await import(new URL("welcome.mjs", tokensE2e).href);

const A = readableName("ma1");
const B = readableName("mb1");
accounts({ A, B });
const a = await newAccount("A", A);
// THE WALK'S DEVICE IS NOT A PERSON'S IN ONE THING: a passkey of Chromium's virtual device is one window's, and a
// passkey copied to another window no longer gives its secret (signup-steps.mjs `openVault`; sign-out-kept-apart.mjs
// keeps two windows for the same reason). The vault's page then asks for "your passkey's password", which this
// passkey never had. ${A}'s passkey was made in the window its sign-up ended in: THAT WINDOW IS KEPT. The second
// account's sign-up is started in a tab of its own, and what ${A} does with its passkey once ${B} is made is done in
// ${A}'s window again. The browser is one all along, and so is what it keeps (the list of accounts, the vault). A
// person's device has no such limit.
const windowOfA = { page: a.page, cdp: a.cdp, authenticatorId: a.authenticatorId };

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
/**
 * A LOOK, NOT A CHECK: the passkey the vault's page was opened for in this step (the first 8 characters of its id,
 * from that page's address), and whose passkey the device of the window at hand says that is. A passkey says whose
 * it is as `<account>@<the chain>`.
 */
const passkeyAsked = async (p) => {
    const hop = p.visited.find((u) => u.includes("/passkey.html"));
    const asked = hop ? new URL(hop).searchParams.get("credential") : null;
    if (!asked) return "the vault's page was not opened for a passkey named by its id";
    const held = (await passkeys(p)).map((c) => ({ id: Buffer.from(c.credentialId, "base64").toString("base64url"), whose: c.says.split("@")[0] }));
    const one = held.find((c) => c.id === asked);
    return `the passkey asked for is ${asked.slice(0, 8)}…, ${one ? `${one.whose}'s on this window's device` : "which this window's device does NOT hold"} (it holds: ${held.map((c) => `${c.id.slice(0, 8)}… of ${c.whose}`).join(", ") || "none"})`;
};
/**
 * A LOOK, NOT A CHECK: what the chain's own record says of `name` now (auth-sig, asked as `record` asks it): its
 * state, its recovery partner, and the change that waits with it, if one does.
 */
const chainSays = async (p, name) => {
    const r = await p.context.request.post(`${S}://auth-sig.${root}/graphql`, {
        headers: { "Content-Type": "application/graphql" },
        data: `{ account(name: "${name}") { state partner pending { kind partner } } }`,
    });
    if (!r.ok()) return `its record could not be read (${r.status()})`;
    const { data, errors } = await r.json();
    const got = data?.account;
    if (!got) return errors ? `its record could not be read (${JSON.stringify(errors).slice(0, 140)})` : "it has no record";
    const waits = got.pending ? `a change waits (${String(got.pending.kind).toLowerCase()}) that names ${got.pending.partner ?? "NO partner"}` : "no change waits";
    return `${String(got.state).toLowerCase()}, partner ${got.partner ?? "nobody"}, ${waits}`;
};
/** A LOOK, NOT A CHECK: what the page at hand says to the person: where it is, the headings it shows and its notices. */
const pageSays = (page) =>
    page
        .evaluate(() => {
            const shown = (el) => !el.hidden && el.getClientRects().length > 0 && (el.textContent ?? "").trim() !== "";
            const words = (selector) => [...document.querySelectorAll(selector)].filter(shown).map((el) => `"${el.textContent.replace(/\s+/g, " ").trim().slice(0, 140)}"`);
            return `${location.host.split(".")[0]}${location.pathname}: ${[...words("h1, h2"), ...words(".si-notice, #notice")].join(" | ") || "no heading and no notice"}`;
        })
        .catch(() => "a page on its way");
const state = async (p, name) => String((await record(p, name))?.state ?? "").toLowerCase();
/**
 * The sign-up service, as an account's recovery partner, is asked for
 * something: the visitor signs in with the provider as they did when they
 * made the account, and `settled` says when the chain shows the result.
 * `pressed`: told what was pressed here, right after each press.
 */
const throughProvider = async (p, name, settled, pressed = async () => {}) => {
    const { page } = p;
    const did = new Set();
    for (const end = Date.now() + 120000; ; ) {
        if (Date.now() > end) throw new Error(`the sign-up service did not act; did: ${[...did].join(", ")}; the page says: ${(await page.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 300)}`);
        if (await settled()) return [...did];
        if (!did.has("provider") && (await visible(page, "#acct-providers button"))) {
            did.add("provider");
            await page.click("#acct-providers button >> nth=0");
            await pressed("the provider's button");
        } else if (!did.has("provider-page") && (await visible(page, "#login"))) {
            did.add("provider-page");
            await page.fill("#login", name);
            await page.click("#approve");
            await pressed("the provider's own page");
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
    await page.goto(`${SIGN_IN}?step=account&app=ipfs&path=/`);
    await page.click(`#acct-list button:has-text("Continue as ${A}")`, { timeout: T });
    await carryOn(a, A, { host: `ipfs.${root}` });
    check((await sessionSub(a, "ipfs")) === A, `ipfs's session is ${await sessionSub(a, "ipfs")}`);
    return `"${said}"; signing key #${r.active.seq}`;
});

await step(a, `the keys of ${A} are rows of the panel under "Key name" and "Key ID": each key by what it does and its number as #N, and its id pressed shows the account's own public key under its row`, async (page) => {
    await manage(page, A);
    const table = page.locator('[data-testid="keys"]');
    await table.waitFor({ timeout: T });
    // (The fault: the table put in one of the two columns the account's facts are laid in, half the panel wide,
    // so that a key shown in full breaks in the middle of its first line.)
    const [wide, within] = [await table.boundingBox(), await table.locator("xpath=..").boundingBox()];
    check(wide.width >= within.width * 0.9, `the table is ${Math.round(wide.width)} px wide in a panel of ${Math.round(within.width)} px`);
    // (As written, not as drawn: the caption is shown in capitals.)
    const headings = (await table.locator(".si-mkeys-head span").allTextContents()).map((t) => t.trim());
    check(JSON.stringify(headings) === JSON.stringify(["Key name", "Key ID"]), `the caption says ${JSON.stringify(headings)}`);
    // (The fault: a table again.)
    check((await table.locator("table, th, td").count()) === 0, "the keys are a table");
    // (The chain's own record of the two keys, asked of the chain and not of the page.)
    const asked = await a.context.request.post(`${S}://auth-sig.${root}/graphql`, { headers: { "Content-Type": "application/graphql" }, data: `{ account(name: "${A}") { owner { key seq } active { key seq } } }` });
    const r = (await asked.json()).data.account;
    // What a key's text is, as bytes: the chain gives it as PEM or as hex of the same bytes
    const bytes = (key) => (key.includes("BEGIN") ? Buffer.from(key.replace(/-----[A-Z ]+-----/g, "").replace(/\s+/g, ""), "base64") : Buffer.from(key.trim(), "hex")).toString("hex");
    const shown = [];
    const ids = [];
    for (const [use, key, name] of [["signing", r.active, `Signing key #${r.active.seq}`], ["owner", r.owner, `Owner key #${r.owner.seq}`]]) {
        const row = table.locator(`[data-key="${use}"]`);
        const said = (await row.locator(".si-mkey-name").evaluate((span) => span.firstChild.textContent)).trim();
        // (The fault: "number 0", which reads as "no key".)
        check(said === name, `the ${use} key is named "${said}", not "${name}"`);
        const id = row.locator(`[data-testid="key-id-${use}"]`);
        const short = (await id.innerText()).trim();
        // THE ID IS THE ONE EVERY SCREEN SHOWS FOR THE KEY: the first 8 hex characters of SHA-256 over the key's DER
        // bytes as the chain holds them, in two groups of four. Worked out here from the chain's own answer.
        // (The fault: an id by another rule than the hand-over pages', so that one key has two ids.)
        const digest = crypto.createHash("sha256").update(Buffer.from(bytes(key.key), "hex")).digest("hex");
        check(short === `${digest.slice(0, 4)} ${digest.slice(4, 8)}`, `the ${use} key's id is shown as "${short}", not "${digest.slice(0, 4)} ${digest.slice(4, 8)}"`);
        // (The id at the panel's right edge, the name at its left.)
        const [rowBox, idBox, nameBox] = [await row.boundingBox(), await id.boundingBox(), await row.locator(".si-mkey-name").boundingBox()];
        check(Math.abs(rowBox.x + rowBox.width - (idBox.x + idBox.width)) <= 1 && Math.abs(nameBox.x - rowBox.x) <= 1, `the ${use} key's name is at ${Math.round(nameBox.x - rowBox.x)} px from the left and its id ends ${Math.round(rowBox.x + rowBox.width - idBox.x - idBox.width)} px from the right`);
        check((await id.getAttribute("aria-label")) === `Show the full key for ${name}`, `the id's label is "${await id.getAttribute("aria-label")}"`);
        check(!(await row.locator(`[data-testid="key-full-${use}"]`).isVisible()), `the ${use} key is shown in full before it is asked for`);
        await id.click();
        const full = (await row.locator(`[data-testid="key-full-${use}"]`).innerText()).trim();
        // (The fault: the page showing a key other than the account's.)
        check(bytes(full) === bytes(key.key), `the ${use} key shown in full is not the chain's key for ${A}`);
        // (The fault: a key whose lines break where the panel ends and not where the key's text does.)
        const [high, unbroken] = await row.locator(`[data-testid="key-full-${use}"]`).evaluate((pre) => {
            const high = pre.offsetHeight;
            const was = pre.style.whiteSpace;
            pre.style.whiteSpace = "pre";
            const unbroken = pre.offsetHeight;
            pre.style.whiteSpace = was;
            return [high, unbroken];
        });
        check(high === unbroken, `the ${use} key shown in full is ${high} px high; with no line of it broken it is ${unbroken} px`);
        check(await row.locator(`[data-testid="key-copy-${use}"]`).isVisible(), "no Copy beside the key");
        // (For a person to look at once: the table with one key shown in full.)
        if (use === "signing") await snap(a, "keys-table-revealed");
        await id.click();
        check(!(await row.locator(`[data-testid="key-full-${use}"]`).isVisible()), `the ${use} key is still shown after its id was pressed again`);
        shown.push(`${name} ${short}`);
        ids.push(short);
    }
    // (The fault: an id taken from what every key begins with.)
    check(new Set(ids).size === 2, `the two keys have one id: ${shown.join(", ")}`);
    return shown.join("; ");
});

// THE COMMAND-LINE CLIENT, for the one check that needs it. PSIBASE is the client and CHAIN_DIR the node's
// directory: the client reaches the node THROUGH ITS SOCKET there (a node started as a person starts one answers it
// there as it answers anybody: the socket is nobody's way round signing in). Never plain http on a port.
const toNode = process.env.PSIBASE && process.env.CHAIN_DIR ? ["-a", `http://${root.replace(/:\d+$/, "")}/`, "--proxy", `unix:${process.env.CHAIN_DIR}/socket`] : undefined;
/**
 * The client. `token`: who is asking, as `psibase login` printed it; it is handed to the client IN ITS ENVIRONMENT
 * (PSIBASE_TOKEN), never as an argument, and is printed nowhere.
 */
const cli = (token, ...args) => {
    const env = { ...process.env };
    delete env.PSIBASE_TOKEN;
    if (token) env.PSIBASE_TOKEN = token;
    return execFileSync(process.env.PSIBASE, [...args, ...toNode], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], timeout: 60000, env });
};
/** What the client said of a failure: its lines that name one, or all it said. */
const clientSaid = (e) => {
    const said = String(e.stderr ?? "") + String(e.stdout ?? "") || String(e.message);
    return (said.split("\n").filter((l) => /abort|error|invalid|refus|fail|denied/i.test(l)).join(" | ") || said).replace(/\s+/g, " ").trim();
};

await step(a, `export signing key: shown on the vault's page after the passkey, as text and as a key file, and nowhere else; the command-line client signs as ${A} with either`, async (page) => {
    await manage(page, A);
    a.log.length = 0;
    await act(page, "Export signing key");
    await page.waitForSelector("#export:not([hidden]) #export-wif", { timeout: T });
    const shownAt = new URL(page.url());
    check(shownAt.host === `vault.${root}` && shownAt.pathname === "/passkey.html", `the key is shown at ${page.url()}`);
    check(prompts(a).get === 1, `the passkey was asked for ${prompts(a).get} times`);
    const wif = (await page.locator("#export-wif").innerText()).trim();
    check(/^[KL][1-9A-HJ-NP-Za-km-z]{51}$/.test(wif), "what is shown is not a key in the usual text form");
    const [download] = await Promise.all([page.waitForEvent("download", { timeout: T }), page.click("#export-download")]);
    check(download.suggestedFilename() === `${A}.active.pem`, `the file is called ${download.suggestedFilename()}`);
    const pem = fs.readFileSync(await download.path(), "utf8");
    check(pem.includes("BEGIN PRIVATE KEY"), "the file is not a private key file");
    const said = (await page.locator("#export-warn").innerText()).trim();
    check(said.includes(`act as ${A}`) && said.includes("signing key #1."), `the page says: "${said}"`);
    await page.click("#export-done");
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    check(!(await page.content()).includes(wif), "the key is on the manage page");
    // The key is the account's signing key on the chain: the command-line
    // client pushes an action as the account with it.
    if (!toNode) return "shown and downloaded; the command-line check was skipped (set PSIBASE and CHAIN_DIR)";
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "export-key-"));
    // (The four files this part writes, by their names: they and the folder are gone when the part ends, passed or failed.)
    const files = { actions: path.join(dir, "actions.json"), key: path.join(dir, `${A}.active.pem`), wif: path.join(dir, `${A}.active.wif`), other: path.join(dir, "other.pem") };
    try {
        // An ordinary action, sent by the account: the chain takes it only with the account's signature. (It asks the
        // node which token the network bills in and changes nothing: no token's number is needed for it, and none is
        // read from a file.)
        fs.writeFileSync(files.actions, JSON.stringify([{ sender: A, service: "genesis", method: "get_token", data: {} }]));
        fs.writeFileSync(files.key, pem, { mode: 0o600 });
        fs.writeFileSync(files.wif, wif + "\n", { mode: 0o600 });
        // THE CLIENT SIGNS IN AS THE ACCOUNT WITH THE KEY FILE, `psibase login`, as packages/local/XAdmin/ui/e2e/
        // production-handover.mjs's command line does: a node that asks its visitors to sign in answers the client's
        // own question before a push (the schema the action is packed with) to nobody else.
        let token = "";
        try {
            token = cli(undefined, "login", "--sign", files.key, A).trim().split("\n").filter(Boolean).pop() ?? "";
        } catch (e) {
            check(false, `the client could not sign in as ${A} with the key file: ${clientSaid(e).slice(-300)}`);
        }
        check(token.length > 20, "psibase login printed no token");
        const push = (key) => {
            try {
                return { ok: true, out: cli(token, "push", "-s", key, files.actions) };
            } catch (e) {
                return { ok: false, out: clientSaid(e) };
            }
        };
        const withPem = push(files.key);
        check(withPem.ok, `the client could not sign with the key file: ${withPem.out.slice(-300)}`);
        const withWif = push(files.wif);
        check(withWif.ok, `the client could not sign with the key text: ${withWif.out.slice(-300)}`);
        // And not with some other key. (Signed in as the account all the same, so that what is refused is the
        // signature; and REFUSED IN THE NODE'S OWN WORDS for the account's missing authorization: a push that fails
        // for anything else, a key file the client cannot read or a node it did not reach, is no such refusal.
        // manage-keys-decide.mjs `refusedForSignature`.)
        fs.writeFileSync(files.other, crypto.generateKeyPairSync("ec", { namedCurve: "secp256k1" }).privateKey.export({ format: "pem", type: "pkcs8" }), { mode: 0o600 });
        const withOther = push(files.other);
        const notRefused = refusedForSignature(withOther, { account: A, action: "genesis::get_token", spelled });
        check(!notRefused, notRefused);
        return `shown, downloaded, and used by the command-line client through the node's socket, signed in as ${A} with the key file, as a key file and as text; another key is refused, in the node's words: "${withOther.out.slice(-200)}"`;
    } finally {
        for (const file of Object.values(files)) fs.rmSync(file, { force: true });
        try {
            fs.rmdirSync(dir);
        } catch (e) {
            console.log(`     LEFT BEHIND: ${dir} (${e.code ?? e.message})`);
        }
    }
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

// NOT WALKED ANY MORE, because what it tested was removed on purpose: "${B} is created BY ${A}, to have an account
// with a recovery partner of the visitor's own" (the supervisor's create-from-account screen: an account is not made
// from another account). What stands in its place: a second account of the same visitor, made through the sign-up
// service as every account is, with its own passkey and the service as its recovery partner.
await step(a, `${B} is a second account of the same visitor, made through the sign-up service as every account is: it has its own record, and ${A} is not its recovery partner`, async () => {
    // (In a tab of its own, with the passkeys the visitor has: a sign-up closes the tab it was started in on its way,
    // and ${A}'s window is to stay. See `windowOfA`.)
    const tab = await a.context.newPage();
    Object.assign(a, { page: tab }, await equip(a, tab, a.hasPrf, windowOfA));
    await tab.goto(`${SIGN_IN}?step=account&app=${app}&path=/`);
    await tab.click('#acct-list button[data-signup="provider"]', { timeout: 30000 });
    a.handle = B;
    await carryOn(a, B);
    const made = await record(a, B);
    check(!!made && made.partner !== A, `${B}'s record is ${JSON.stringify(made)}`);
    return `${B}'s recovery partner is ${made?.partner}`;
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

// NOT WALKED ANY MORE: "send new keys to the recovery partner: carried through the vault's page the same way, for the
// frozen ${B}". The page offers that for an account whose recovery partner is ANOTHER ACCOUNT, and this suite had
// one only because ${B} was created by ${A} with ${A} as its partner, on the screen that was removed on purpose. An
// account made through the sign-up service has the service as its partner, and what the page offers for it, frozen,
// is "Recover this account" (a sign-in with the provider, as when it was made; the pause step above walks that way
// for ${A}). What is checked here is what the page offers.
await step(a, `for the frozen ${B}, whose recovery partner is the sign-up service, the page offers "Recover this account" and no "Send new keys to the recovery partner"`, async (page) => {
    await manage(page, B);
    await page.locator('.si-actions >> text="Recover this account"').first().waitFor({ state: "visible", timeout: 30000 });
    const offered = (await page.locator(".si-actions button").allInnerTexts()).map((t) => t.split("\n")[0].trim());
    check(!offered.some((t) => t.includes("Send new keys to the recovery partner")), `the page offers: ${offered.join(" | ")}`);
    return `offered: ${offered.join(" | ")}`;
});

// (What ${B} had to do with its passkey is done. The tab it was made in is closed, and the visitor is in ${A}'s
// window again, where ${A}'s passkey gives its secret: see `windowOfA`.)
await a.page.close();
Object.assign(a, windowOfA);

await step(a, `change recovery partner: the name typed is carried through the vault's page, and ${A} waits for its present partner`, async (page) => {
    await manage(page, A);
    await security(page);
    a.log.length = 0;
    a.visited.length = 0;
    // (The field is found by what it is called, "New recovery partner": the page gives it that as its accessible name
    // (sign-in/name-fields.ts, set by common-lib's quiet-field as `aria-label`). Never by the example drawn in it.)
    await page.locator("#view-manage").getByRole("textbox", { name: "New recovery partner", exact: true }).fill(B);
    await page.click('#view-manage button:has-text("Change recovery partner")');
    // (Where the notice does not come, the failure says which passkey was asked for: see `windowOfA`.)
    const said = await mgNotice(page, "Requested.").catch(async (e) => {
        throw new Error(`${e.message.split("\n")[0]}; ${await passkeyAsked(a).catch(() => "what the device holds could not be read")}`);
    });
    const did = hopped(a);
    check(did.hops === 1 && did.get === 1, `the passkey: ${JSON.stringify(did)}`);
    check((await state(a, A)) === "paused", `${A} is ${await state(a, A)}`);
    // (And a look at what the chain holds for it: the page's notice does not name the partner asked for.)
    return `"${said}"; ${await passkeyAsked(a)}; the chain's record of ${A}: ${await chainSays(a, A)}`;
});

await step(a, `the sign-up service, still ${A}'s partner, approves the change after a provider sign-in: ${B} is ${A}'s recovery partner`, async (page) => {
    await manage(page, A);
    // LOOKS, NOT CHECKS, said in the step's line and in its failure. The step's end is the chain's, and a page that
    // says it is done proves nothing of it; so, with the seconds since the first look: what the chain's record said
    // of ${A} and what the page said to the person, at each press and each time either changed, and what the browser
    // asked the sign-up service (its provider and partner paths) and the chain (a push) for, with each answer's
    // status. A request's body is not looked at; of an answer only a refusal's words.
    const began = Date.now();
    const when = () => `${((Date.now() - began) / 1000).toFixed(1)} s`;
    const seen = { chain: [], page: [], asked: [] };
    const note = (list, what, at) => {
        if (!at && list.at(-1)?.what === what) return;
        list.push({ what, said: `${when()}${at ? ` (${at})` : ""}: ${what}` });
    };
    const look = async (at) => {
        note(seen.chain, await chainSays(a, A).catch((e) => `its record could not be read (${e.message.split("\n")[0].slice(0, 100)})`), at);
        note(seen.page, await pageSays(a.page), at);
    };
    const hear = async (answer) => {
        const to = new URL(answer.url());
        const service = to.host.split(".")[0];
        if (!(service === "x-signup" && /^\/(oauth|partner)\//.test(to.pathname)) && !to.pathname.endsWith("/push_transaction")) return;
        const line = `${when()}: ${answer.request().method()} ${service}${to.pathname} answered ${answer.status()}`;
        const why = answer.status() < 400 ? "" : await answer.text().then((text) => `, "${text.replace(/\s+/g, " ").slice(0, 140)}"`, () => "");
        seen.asked.push(line + why);
    };
    // (A long list is said by its first ten and its last six: the end is what the failure is about.)
    const told = (list) => (list.length <= 16 ? list : [...list.slice(0, 10), { said: `(${list.length - 16} more left out here)` }, ...list.slice(-6)]).map((one) => one.said).join("; ");
    const story = () => `THE CHAIN'S RECORD of ${A}: ${told(seen.chain)}. THE PAGE SAID: ${told(seen.page)}. ASKED FOR, as the browser's events showed it: ${seen.asked.join("; ") || "nothing on those paths"}`;
    a.context.on("response", hear);
    try {
        await look("before the press");
        await act(page, "Approve now");
        await look('"Approve now" pressed');
        const did = await throughProvider(
            a,
            A,
            async () => {
                await look();
                return (await record(a, A))?.partner === B;
            },
            (what) => look(`${what} pressed`),
        );
        return `did: ${did.join(", ")}; partner ${(await record(a, A)).partner}. ${story()}`;
    } catch (e) {
        await look("at the failure").catch(() => {});
        throw new Error(`${e.message.split("\n")[0]}. ${story()}`);
    } finally {
        a.context.off("response", hear);
    }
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

// ------------------------------------------------ a key replaced elsewhere
//
// An account's signing key is replaced on ANOTHER device ("Sign out other
// devices" there), and what this browser, which still keeps the old one,
// then does. Two devices need one passkey on both: the virtual
// authenticator's passkeys can be copied, but not the secret a passkey
// derives, so the account here has a passkey that works with a password
// (the password is the part that travels).

const C = readableName("mc1");
accounts({ C });
const clpsi = process.env.CLPSI ?? path.join(os.homedir(), "clpsi-signin-test/clpsi");
/** Whether the steps that hand a key to a terminal are walked (TERMINAL=0: they are not, and say so). */
const TERMINAL = process.env.TERMINAL !== "0";
/**
 * A STEP THAT HANDS A KEY TO A TERMINAL: walked against the terminal client's listener (`terminal`), or, with
 * TERMINAL=0, NOT WALKED and said so in a line of its own. A step that is not walked is not counted (LAST_STEP).
 */
const terminalStep = async (p, label, fn) => {
    if (TERMINAL) return step(p, label, fn);
    console.log(`NOT WALKED ${label} (TERMINAL=0): it needs the terminal client, CLPSI=<the built clpsi>`);
};
const work = fs.mkdtempSync(path.join(os.tmpdir(), "manage-keys-"));
const children = [];
// ON ANY END OF THE WALK FROM HERE (its last step, a step that failed, LAST_STEP, a signal the browser library ends
// the run on): the terminal clients it started are ended, and ITS WORK FOLDER GOES: the one file that is ever written
// in it, by its name, and then the folder itself, which is removed only if it is empty. Nothing is removed by a
// pattern. (An end nothing can act at, a kill that cannot be caught, leaves the folder.)
process.on("exit", () => {
    children.forEach((child) => child.kill());
    try {
        fs.rmSync(path.join(work, "onetime.pem"), { force: true });
        fs.rmdirSync(work);
    } catch (e) {
        console.log(`LEFT BEHIND: the walk's work folder ${work} (${e.code ?? e.message})`);
    }
});
const text = async (page) => (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
/** The number the chain had for each signing key the walk read there, by the account and the key. */
const numbers = new Map();
const chainKey = async (p, name) => {
    const r = await p.context.request.post(`${S}://auth-sig.${root}/graphql`, {
        headers: { "Content-Type": "application/graphql" },
        data: `{ account(name: "${name}") { active { key seq } } }`,
    });
    const active = (await r.json()).data.account.active;
    numbers.set(`${name} ${xOf(active.key)}`, String(active.seq));
    return active;
};
/**
 * WHICH OF AN ACCOUNT'S KEYS A VAULT KEEPS (`id`), as the number the chain had for it when the walk read it there
 * (`chainKey`). Never written from what the steps before are thought to have left: a step that is not walked
 * (TERMINAL=0) leaves a vault with another key than the walk with it does. A key the walk never read on the chain
 * has no number, and is said so.
 */
const numberOf = (name, id) => numbers.get(`${name} ${xOf(id)}`) ?? "(a key the walk never read on the chain)";
// A public key however it is written (PEM, the hex of its DER, or the vault's "k1:<point>"), as its x.
const xOf = (key) => {
    const der = key.startsWith("k1:") ? "3036301006072a8648ce3d020106052b8104000a032200" + key.slice(3) : key;
    const k = der.includes("BEGIN") ? crypto.createPublicKey(der) : crypto.createPublicKey({ key: Buffer.from(der, "hex"), format: "der", type: "spki" });
    return k.export({ format: "jwk" }).x;
};
/** Answers the vault's page when it asks for the passkey's password, until `over` says the step is done. */
const withPassword = async (p, password, over) => {
    for (const end = Date.now() + 90000; ; ) {
        if (Date.now() > end) throw new Error(`not done in 90 s; the page says: ${(await text(p.page)).slice(0, 300)}`);
        if (await over()) return;
        if (await visible(p.page, "#fb-ask:not([hidden]) #fb-input")) {
            await p.page.fill("#fb-input", password);
            await p.page.click('#fb-form button[type="submit"]');
        } else if (await visible(p.page, "#view-password:not([hidden]) #pw-input")) {
            await p.page.fill("#pw-input", password);
            await p.page.click('#pw-form button[type="submit"]');
        }
        await p.page.waitForTimeout(300);
    }
};
/** The terminal client's listener in its test mode (it asks no node), told the account it is for: the link, its code, and what arrived. */
const terminal = async (chain, account) => {
    const keyFile = path.join(work, "onetime.pem");
    if (!fs.existsSync(keyFile)) {
        const ec = execFileSync("openssl", ["ecparam", "-name", "prime256v1", "-genkey", "-noout"]);
        fs.writeFileSync(keyFile, execFileSync("openssl", ["pkcs8", "-topk8", "-nocrypt"], { input: ec }), { mode: 0o600 });
    }
    const port = await new Promise((resolve, reject) => {
        const s = net.createServer();
        s.on("error", reject);
        s.listen(0, "127.0.0.1", () => {
            const { port } = s.address();
            s.close(() => resolve(port));
        });
    });
    const child = spawn(clpsi, ["sign-in", "--test-key", keyFile, "--account", account, "--port", String(port), "--chain", chain, "--root", root, "--json"], {
        env: { ...process.env, CLPSI_TEST_SIGN_IN: "1", CLPSI_SIGNIN_TIMEOUT_S: "120" },
        stdio: ["ignore", "pipe", "pipe"],
    });
    children.push(child);
    const lines = [];
    let pending = "";
    child.stdout.on("data", (d) => {
        pending += d;
        for (let at; (at = pending.indexOf("\n")) >= 0; pending = pending.slice(at + 1)) {
            const line = pending.slice(0, at).trim();
            if (line) lines.push(JSON.parse(line));
        }
    });
    const next = async () => {
        for (const end = Date.now() + 60000; Date.now() < end; ) {
            if (lines.length) return lines.shift();
            await new Promise((r) => setTimeout(r, 100));
        }
        throw new Error("the terminal client said nothing in 60 s");
    };
    return { ...(await next()), next, stop: () => child.kill() };
};
/** Hands the account's key to a terminal from the vault's page; what the listener says arrived, and its tab. */
const handOver = async (p, name, password) => {
    const t = await terminal(await chainId(p), name);
    try {
        await p.page.goto("about:blank");
        await p.page.goto(t.link);
        await p.page.waitForSelector("#view-start:not([hidden])", { timeout: T });
        await p.page.fill("#cl-name", name);
        // (The terminal's code, typed before the passkey is asked for.)
        await p.page.fill("#cl-code", t.code);
        const opened = p.context.waitForEvent("page", { timeout: 90000 });
        await p.page.click("#cl-approve");
        await withPassword(p, password, async () => (await visible(p.page, "#view-send:not([hidden])")) || (await visible(p.page, "#notice:not([hidden])")));
        // (The password took longer than the browser remembers a click: one more press sends it.)
        if (await visible(p.page, "#cl-send:not([hidden])")) await p.page.click("#cl-send");
        const tab = await opened;
        const arrived = await t.next();
        await tab.waitForLoadState("domcontentloaded").catch(() => {});
        const said = (await tab.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
        await tab.close();
        return { arrived, said };
    } finally {
        t.stop();
    }
};
/** A transfer of 1 from the wallet's Send form; what the page says a few seconds later. */
const sendOne = async (p) => {
    await p.page.goto(`${S}://${wallet}.${root}/send`);
    await p.page.waitForSelector("#send-to", { timeout: T });
    await p.page.fill("#send-to", "prod");
    await p.page.fill("#send-amount", "1");
    await p.page.waitForSelector('form button[type="submit"]:not([disabled])', { timeout: T });
    p.log.length = 0;
    await p.page.click('form button[type="submit"]');
    for (const end = Date.now() + 20000; Date.now() < end; ) {
        const now = await text(p.page);
        if (/Could not send/.test(now)) return { sent: false, said: now.slice(now.indexOf("Could not send")).slice(0, 220) };
        if (new URL(p.page.url()).pathname.startsWith("/token/")) return { sent: true, said: "" };
        await p.page.waitForTimeout(200);
    }
    return { sent: false, said: `(neither sent nor refused in 20 s) ${(await text(p.page)).slice(-200)}` };
};

/**
 * WHAT A SIGN-UP THROUGH THE PAGES LEAVES IN THE WALLET (gofractally/psibase#2532): the account's first transaction,
 * signed in the vault's window, accepted the network's token and took the invite's gift. NOTHING WAITS, and the
 * person has nothing to press before they can send. What they see: the wallet's list has ONE row of the network's
 * token, named as the wallet names it, with the gift as the amount that is theirs and no line of something waiting;
 * and that token's own screen shows the gift as the account's own, with no acceptance asked and nothing held for it
 * by `genesis` (Tokens e2e welcome.mjs `giftIsOwn`). The token's number is read from the row. Returns what was
 * seen, of which token.
 *
 * THE LIST IS READ HERE AND JUDGED BY manage-keys-decide.mjs `giftInList`, a function of the reading alone (its
 * three conditions are held without a browser, manage-keys-decide.selftest.mjs). A list is drawn as its answers
 * arrive: it is read until it is as a sign-up leaves it, a minute at most, and what it failed with is the reason
 * for what was read last.
 */
const giftArrived = async (p) => {
    await p.page.goto(`${S}://${wallet}.${root}/`);
    const row = p.page.locator('a[data-testid="token-row"]').filter({ has: p.page.locator('[data-testid="token-name"]', { hasText: new RegExp(`^\\s*${NETWORK_TOKEN}\\s*$`) }) });
    await row.first().waitFor({ timeout: 60000 });
    const words = async (locator) => ((await locator.count()) ? (await locator.first().innerText({ timeout: 2000 })).replace(/\s+/g, " ").trim() : undefined);
    /** The list's rows of the network's token; of the first, the amount that is the person's own and the line of something waiting. */
    const reading = async () => ({ rows: await row.count(), amount: await words(row.first().locator('[data-testid="token-amount"]')), waiting: await words(row.first().locator('[data-testid="token-waiting"]')) });
    let why = "the wallet's list could not be read";
    for (const end = Date.now() + 60000; ; ) {
        // (A row redrawn between two questions answers neither: that reading is left out, and the list is read again.)
        const read = await reading().catch(() => undefined);
        if (read) why = giftInList(read, { token: NETWORK_TOKEN, gift: WELCOME });
        if (!why || Date.now() > end) break;
        await p.page.waitForTimeout(300);
    }
    check(!why, why);
    const psi = (await row.getAttribute("data-token")) ?? "";
    check(/^\d+$/.test(psi), `the row of ${NETWORK_TOKEN} names its token as ${JSON.stringify(psi)}`);
    return `${await giftIsOwn(p.page, { root, psi })} (token ${psi})`;
};

let c;
let d;
let stale;
await step(a, `${C} is made in a first browser and signed in to in a second with the same passkey; in the SECOND, "Sign out other devices" replaces ${C}'s signing key`, async () => {
    // The first browser signs up at the wallet. (The step is in ITS window from here: what a failure records is of
    // the window the step stands in, signin-lib.mjs `goesOnIn`.)
    c = goesOnIn(await person("C", false));
    await c.page.goto(`${SIGN_IN}?app=${wallet}&path=%2F`);
    await welcome(c.page);
    await signUp(c, C, { host: `${wallet}.${root}` });
    check(c.password, "the passkey's password was not shown");
    const first = await chainKey(c, C);
    const kept = await vaultKeys(c);
    check(kept.length === 1 && xOf(kept[0].id) === xOf(first.key), `the first browser's vault keeps ${JSON.stringify(kept)}`);
    stale = kept[0].id;
    // While its key is the chain's: what the sign-up gave is the account's own, in the wallet, with nothing for the
    // person to press: there is something to send.
    const gift = await giftArrived(c);
    // The second browser: the same passkey, and its password typed. (The step is in its window from here.)
    d = goesOnIn(await person("D", false));
    for (const credential of (await c.cdp.send("WebAuthn.getCredentials", { authenticatorId: c.authenticatorId })).credentials)
        await d.cdp.send("WebAuthn.addCredential", { authenticatorId: d.authenticatorId, credential });
    await d.page.goto(`${SIGN_IN}?app=${wallet}&path=%2F`);
    await welcome(d.page);
    await d.page.fill("#start-name", C);
    await buttonSays(d.page, "Log in");
    await d.page.click("#btn-create");
    await carryOn(d, C, { host: `${wallet}.${root}`, password: c.password });
    await manage(d.page, C);
    await act(d.page, "Sign out other devices");
    await withPassword(d, c.password, async () => ((await d.page.locator("#mg-notice").innerText().catch(() => "")) ?? "").includes("Other devices can no longer sign"));
    const now = await chainKey(d, C);
    check(String(now.seq) === "1" && xOf(now.key) !== xOf(first.key), `the chain's signing key is ${JSON.stringify(now)}`);
    check(xOf((await vaultKeys(c))[0].id) === xOf(first.key), "the first browser's vault changed by itself");
    return `${gift}; signing key #${now.seq} on the chain; the first browser's vault still keeps #${numberOf(C, stale)}`;
});

await terminalStep(c, `the terminal sign-in page, in the first browser, which still keeps the OLD key: it reads ${C}'s present key from the chain, the passkey is used once, and the PRESENT key is handed over; the vault keeps the present key afterwards`, async () => {
    c.log.length = 0;
    const { arrived, said } = await handOver(c, C, c.password);
    const now = await chainKey(c, C);
    check(arrived.ok && arrived.account === C, `the listener says ${JSON.stringify(arrived)}`);
    check(xOf(arrived.publicKey) === xOf(now.key), "the key handed over is not the account's present signing key");
    check(xOf(arrived.publicKey) !== xOf(stale), "the key handed over is the old one");
    check(prompts(c).get === 1, `the passkey was asked for ${prompts(c).get} times`);
    const kept = await vaultKeys(c);
    check(kept.length === 1 && kept[0].account === C && xOf(kept[0].id) === xOf(now.key), `the vault keeps ${JSON.stringify(kept)}`);
    return `handed over signing key #${now.seq} with one use of the passkey; the vault keeps it; the listener's tab: "${said.slice(0, 60)}"`;
});

await step(c, `the signing key is replaced on the other device again, so that the first browser keeps an old key once more`, async () => {
    // (Done in the second browser's window: the step stands there.)
    goesOnIn(d);
    await manage(d.page, C);
    await act(d.page, "Sign out other devices");
    await withPassword(d, c.password, async () => ((await d.page.locator("#mg-notice").innerText().catch(() => "")) ?? "").includes("Other devices can no longer sign"));
    const now = await chainKey(d, C);
    const kept = await vaultKeys(c);
    check(String(now.seq) === "2" && kept.length === 1 && xOf(kept[0].id) !== xOf(now.key), `the chain has ${JSON.stringify(now.seq)}; the first browser's vault keeps ${JSON.stringify(kept)}`);
    return `signing key #${now.seq} on the chain; the first browser's vault keeps #${numberOf(C, kept[0].id)}`;
});

// ONE CHECK OF THE STEP BELOW IS OPEN (open-lines.mjs; gofractally/psibase#2905, which decides who leads the visitor
// to the passkey): the supervisor's frame tells the page to send the visitor to sign in (PSIBASE_SIGN_IN_REQUIRED)
// and fails the call with "needs-user: no key for …", but only common-lib's legacy `Supervisor` class listens for
// that message. The wallet is on the client-plugin channel, which has no listener for it: the visitor stays on
// /send. (Named here, where the walk reaches it, and not at the walk's top: a walk that LAST_STEP ends before this
// step holds no open check, and a listed check that is never reached is a failure of the walk's end.)
openOn({
    "replaced-key-led-to-the-passkey-and-back": { issue: "2905", says: [/^pressed "Send" with a replaced key of \S+ in this browser's vault: led nowhere, the page is still \/send$/] },
});
let told = "";
/** Whether the press of the step below led the visitor to the passkey's way. The step after it is run only then. */
let led = false;
await step(c, `in the first browser, NOT signed out: a transfer in the open wallet is not sent; the visitor is taken through ${C}'s passkey, the vault takes the PRESENT key, and they are told why (the key was changed on another device), that the transfer was not sent and that it can be done again`, async (page) => {
    await page.goto(`${S}://${wallet}.${root}/send`);
    await page.waitForSelector("#send-to", { timeout: T });
    await page.fill("#send-to", "prod");
    await page.fill("#send-amount", "1");
    await page.waitForSelector('form button[type="submit"]:not([disabled])', { timeout: T });
    c.log.length = 0;
    c.visited.length = 0;
    await page.click('form button[type="submit"]');
    // The wallet's page is sent to the sign-in page, which asks for the
    // account's passkey (and, for this passkey, its password) on the
    // vault's page, and then says what happened.
    // LED NOWHERE is what the open check is listed for, and it is taken for that only where the page's console has
    // the supervisor's own refusal ("needs-user: no key for …") and the visitor is still on the wallet's page 15 s
    // after the press. Anything else that keeps the visitor from the end screen fails the step as it always did.
    // A LOOK, NOT A CHECK, for the step's line: what the wallet said to the person meanwhile (its notice of a
    // command that failed goes away by itself), read while it stands.
    const pressed = Date.now();
    let notice = "";
    await withPassword(c, c.password, async () => {
        if (await visible(page, "#view-done:not([hidden]) #done-go:not([hidden])")) return (led = true);
        if (new URL(page.url()).host !== `${wallet}.${root}`) return false;
        if (!notice) {
            const now = await text(page);
            if (now.includes("Could not send")) notice = now.slice(now.indexOf("Could not send")).slice(0, 220);
        }
        return Date.now() - pressed > 15000 && c.log.some((l) => l.includes("needs-user: no key for"));
    });
    // LED TO THE PASSKEY'S WAY (gofractally/psibase#2905 decides who leads).
    held("replaced-key-led-to-the-passkey-and-back", led, `pressed "Send" with a replaced key of ${C} in this browser's vault: led nowhere, the page is still ${new URL(page.url()).pathname}`);
    if (!led) {
        // WHAT WAS SEEN, for the line of the open check: looks, not checks.
        const still = await text(page);
        const refusal = (c.log.find((l) => l.includes("needs-user: no key for")) ?? "").replace(/\s+/g, " ").slice(0, 260);
        return `NOT LED (held open, gofractally/psibase#2905): ${Math.round((Date.now() - pressed) / 1000)} s after "Send" was pressed the visitor is still at ${new URL(page.url()).host.split(".")[0]}${new URL(page.url()).pathname}; the wallet's notice while it stood: ${notice ? `"${notice}"` : "NONE was seen"}; the page now says ${still.includes("Could not send") ? `"${still.slice(still.indexOf("Could not send")).slice(0, 220)}"` : "nothing of it to the person"}; the page's console: ${refusal}`;
    }
    told = (await page.locator("#done-detail").innerText()).trim();
    check(new URL(page.url()).host === `supervisor.${root}`, `the visitor is at ${page.url()}`);
    check(told.includes(`${C}'s signing key was changed on another device`) && told.includes("was not sent") && told.includes("do it again"), `the page says: ${told}`);
    const now = await chainKey(c, C);
    const kept = await vaultKeys(c);
    check(kept.length === 1 && kept[0].account === C && xOf(kept[0].id) === xOf(now.key), `the vault keeps ${JSON.stringify(kept)}`);
    const did = hopped(c);
    check(did.get === 1 && did.create === 0, `the passkey: ${JSON.stringify(did)}`);
    const button = (await page.locator("#done-go").innerText()).trim();
    await page.click("#done-go");
    await page.waitForURL((u) => u.host === `${wallet}.${root}`, { timeout: T });
    return `"${told}" [${button}]; passkey used ${did.get} time(s); the vault keeps signing key #${now.seq}`;
});

// (Done again only by a visitor who was led through the passkey: where they were not, this browser's vault still
// keeps the replaced key, the transfer would fail as it did, and that is the open check's to say, once. The step is
// then NOT RUN, said in a line of its own, and not counted.)
if (led)
    await step(c, "done again, the transfer goes through, and the passkey is not asked for", async () => {
        c.log.length = 0;
        const tried = await sendOne(c);
        check(tried.sent, `the wallet still cannot send: ${tried.said}`);
        check(prompts(c).get === 0, "the passkey was asked for again");
        return "sent";
    });
else console.log(`NOT RUN done again, the transfer goes through, and the passkey is not asked for — depends on step ${passed} (#2905): the visitor was not led through the passkey`);

await terminalStep(c, `AFTER: the terminal sign-in page hands over ${C}'s PRESENT signing key`, async () => {
    const { arrived, said } = await handOver(c, C, c.password);
    const now = await chainKey(c, C);
    check(arrived.ok && arrived.account === C, `the listener says ${JSON.stringify(arrived)}`);
    check(xOf(arrived.publicKey) === xOf(now.key), "the key handed over is not the account's signing key");
    return `signing key #${now.seq}; the listener's tab: "${said.slice(0, 60)}"`;
});

await step(c, `the signing key is replaced on the other device once more, and the first browser, which again keeps an old key, is signed out: the vault keeps no key of ${C}'s`, async (page) => {
    // (First in the second browser's window, then in the first's again: the step stands where it acts.)
    goesOnIn(d);
    await manage(d.page, C);
    await act(d.page, "Sign out other devices");
    await withPassword(d, c.password, async () => ((await d.page.locator("#mg-notice").innerText().catch(() => "")) ?? "").includes("Other devices can no longer sign"));
    const now = await chainKey(d, C);
    const before = await vaultKeys(c);
    check(before.length === 1 && xOf(before[0].id) !== xOf(now.key), `the first browser's vault keeps ${JSON.stringify(before)}`);
    goesOnIn(c);
    await page.goto(`${SIGN_IN}?step=manage&app=${wallet}&path=/`);
    await page.waitForSelector("#btn-forget:not([hidden])", { timeout: T });
    await page.click("#btn-forget");
    await welcome(page);
    const left = await vaultKeys(c);
    check(left.length === 0, `after the sign-out the vault still keeps ${JSON.stringify(left)}`);
    return `signing key #${now.seq} on the chain; the vault kept an older one, and keeps none after the sign-out`;
});

await step(a, "signing out of the browser removes every key the vault kept for its accounts", async () => {
    const before = await vaultKeys(a);
    check(before.length >= 1, "the vault kept no key before the sign-out");
    await signOutEverywhere(a);
    const left = await vaultKeys(a);
    check(left.length === 0, `the vault still keeps ${JSON.stringify(left)}`);
    return `${before.length} key(s) before, none after`;
});

// (A LAST_STEP beyond the walk's last step ended nothing early: said, so that nobody reads it as having.)
// (And a step that was not run because the open check stands is said again here: the count above it is of the steps that were run.)
await done(`accounts: ${A}, ${B}${led ? "" : "\nNOT RUN: 1 step, which depends on the open check (#2905)."}${TERMINAL ? "" : "\nNOT WALKED: 2 steps, which hand a key to a terminal (TERMINAL=0)."}${lastStep !== undefined && lastStep > passed ? `\nLAST_STEP=${lastStep}: the walk ran ${passed} steps to its last, and LAST_STEP ended nothing early.` : ""}`);
