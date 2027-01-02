// REPLAY PROTECTION AS A PERSON MEETS IT (gofractally/psibase#2512), in
// Chromium with virtual passkeys, against a running node.
//
// The wallet's transactions here are SEQUENCED: each header carries the
// account's next sequence, counted from the head block's time. Steps 1 to
// 5 walk what that means in a browser; step 6, one that is not sequenced:
//
//   1  an account held by a key file is brought to this browser (the
//      sign-in page's import), claims its welcome in the wallet (a
//      sequenced transaction: the account's `txSequence` on the chain is
//      the sequence the plugin said it signed);
//   2  a transfer from the wallet: `txSequence` advances to its sequence;
//   3  three transfers one after the other: three rising sequences, all
//      applied;
//   4  A SECOND DEVICE (another browser profile, the same account): a
//      transfer from each at the same moment. One is applied as signed;
//      the other is applied too, either with a sequence of its own or
//      after the supervisor signed it again, once, with the next;
//   5  THE SENTENCE: device B's push is held on its way while device A
//      sends, so B's sequence is used when it arrives; it is signed again
//      and held again while A sends once more. Now B's person reads
//      "Another transaction of <account> was signed elsewhere a moment
//      ago: try again." They press again and it is applied;
//   6  the owner key's transaction from the sign-in pages ("Change it to
//      your passkey") is NOT sequenced: the account's `txSequence` stays.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem \
//   CHAIN_DIR=<chain directory> PSIBASE=<path to the psibase client> \
//   APP=tokens SHOTS=<dir> node replay-modes.mjs <port>
//
// Run from a directory that holds this file, signin-lib.mjs and the
// Tokens suite's chain-cli.mjs, welcome.mjs and groups.mjs (or name their
// directory with TOKENS_E2E), and a node_modules with playwright-core.
// The node's head is one packed record (doc/consensus/claims.md), read by
// the shared library's reader from its BUILT entry (dist/tapos.js: plain
// node loads no source that takes the format library). From elsewhere:
// COMMON_LIB_SRC = the library's src/ (ends in a slash; dist/ beside it).
// TOKENS_E2E and COMMON_LIB_SRC are the bases of imports: each is a file:
// URL that ends in a slash. In this tree the Tokens suite's files are not
// beside this file: TOKENS_E2E names packages/user/Tokens/ui/e2e/ (where
// names.mjs is, which chain-cli.mjs takes from beside itself).
//
// IT WRITES pictures into SHOTS; where SHOTS is not set, into the folder
// signin-lib.mjs names: one fixed folder, which does NOT move with the
// temporary directory (TMPDIR) and is left there. Into a new folder of
// the temporary directory, which it leaves there, it writes the public
// half of each key it makes. (chain-cli.mjs keeps a key file of its own
// in the temporary directory for as long as the walk runs.)
//
// NETWORK_TOKEN_ID (chain-cli.mjs) is the number of the network's token,
// which steps 1 to 5 send in the wallet: where it is not set the walk ends
// before its first step. A chain booted from this tree's packages alone
// has none: no package of the tree names a token as the network's.
// STEP 7, after step 6, signs a visitor up with a passkey: on a chain
// where sign-up is not open it fails. SIGNUP=0 leaves it out.
//
// ONLY=6 runs step 6 alone. Steps 0 to 5 and step 7 are
// left out, with what only they use (the two accounts of the wallet's
// steps and their two devices), and no token is asked for: step 6 makes
// its own account and its own device and sends no token. (The account's
// welcome is paid only where NETWORK_TOKEN_ID names a token: chain-cli.mjs
// `fund`.) Green is then "1 passed, 0 failed". Step 6 needs a chain with
// the sign-up service installed and the identity gate on:
// client-host-chain.mjs beside this file makes one where it is run
// without `--bare`. Any other value of ONLY ends the walk before
// anything is loaded or started, with the status 2.
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

// (ONLY, read before anything is loaded: signin-lib.mjs starts the browser
// as it is loaded. Step 6 is the one step that can be asked for alone.)
const alone = process.env.ONLY === "6";
if (process.env.ONLY !== undefined && !alone) {
    console.error(`replay-modes.mjs: ONLY is ${JSON.stringify(process.env.ONLY)}: the one step that runs alone is 6 (ONLY=6). Nothing was started.`);
    process.exit(2);
}

process.env.APP ??= "tokens";
const { S, SIGN_IN, T, accounts, app, browser, carryOn, check, person, port, readableName, record, root, sessionSub, shots, toFirstScreen } = await import("./signin-lib.mjs");
const tokensE2e = process.env.TOKENS_E2E ?? new URL("./", import.meta.url).href;
const { findCli } = await import(new URL("chain-cli.mjs", tokensE2e).href);
const { claimWelcome } = await import(new URL("welcome.mjs", tokensE2e).href);
const commonLibSrc = process.env.COMMON_LIB_SRC ?? new URL("../../../CommonApi/common/packages/common-lib/src/", import.meta.url).href;
const { signatureBudget } = await import(new URL("transaction-bytes.ts", commonLibSrc).href);
const { readSigningHead } = await import(new URL("../dist/tapos.js", commonLibSrc).href);
const cli = findCli(port);
if (!cli) throw new Error("the command-line client or the chain's socket was not found: set PSIBASE and CHAIN_DIR");
const PSI = cli.networkToken();
if (!PSI && !alone) throw new Error("this chain has no network token: the walk sends it");
const APP = `${S}://${app}.${root}`;
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "replay-modes-"));

// ------------------------------------------------------------- the steps

const results = [];
let shotNo = 0;
const snap = async (p, name) => {
    const file = `${shots}/${String(++shotNo).padStart(2, "0")}-${p.label}-${name}.png`;
    await p.page.screenshot({ path: file, fullPage: true }).catch(() => {});
    return file;
};
const step = async (id, label, p, fn) => {
    // (ONLY=6: every other step is left out, and is not counted.)
    if (alone && id !== "6") return;
    try {
        const out = await fn(p?.page);
        results.push({ id, ok: true });
        console.log(`PASS ${id} ${label}${out ? " — " + out : ""}`);
        return true;
    } catch (e) {
        results.push({ id, ok: false });
        console.log(`FAIL ${id} ${label} — ${e.message.split("\n")[0]}`);
        if (p) {
            console.log(`     at ${p.page.url()}  (${await snap(p, `fail-${id}`)})`);
            const text = await p.page.locator("body").innerText().catch(() => "");
            console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 500));
            for (const l of p.said.slice(-12)) console.log("     " + l);
        }
        return false;
    }
};

// ------------------------------------------------------------- the chain

/** The account's last sequence, as the chain has it (`Accounts::getAccount(account).txSequence`). */
const txSequence = async (p, account) => {
    const r = await p.context.request.post(`${S}://accounts.${root}/graphql`, {
        headers: { "Content-Type": "application/graphql" },
        data: `query { getAccount(accountName: "${account}") { txSequence } }`,
    });
    if (!r.ok()) throw new Error(`the accounts query answered ${r.status()}: ${(await r.text()).slice(0, 120)}`);
    return (await r.json()).data.getAccount.txSequence;
};
/** The node's answer for its head, asked as a signer asks (`GET /common/tapos/head`). */
const headAnswer = (p) => p.context.request.get(`${S}://supervisor.${root}/common/tapos/head`);
/**
 * The head in that answer: ONE PACKED RECORD, read by the shared library's reader, which takes only bytes that
 * are the record and hold together (its index names its block; the block's id begins with its number).
 */
const headOf = async (r) => {
    if (r.status() !== 200) throw new Error(`the node answered ${r.status()} for its head: ${(await r.text()).slice(0, 120)}`);
    return readSigningHead(new Uint8Array(await r.body()));
};
/** The node's head, as a signer reads it: asked now, once where it is wanted. */
const head = async (p) => headOf(await headAnswer(p));

/** An account of `name` held by a new secp256k1 key file, with fuel and a welcome that waits. */
const heldByKeyFile = (name) => {
    const pair = crypto.generateKeyPairSync("ec", { namedCurve: "secp256k1" });
    fs.writeFileSync(path.join(dir, `${name}.pub`), pair.publicKey.export({ format: "pem", type: "spki" }));
    cli.run(["create", "-k", path.join(dir, `${name}.pub`), name]);
    cli.fund(name);
    return { pair, pem: pair.privateKey.export({ format: "pem", type: "pkcs8" }) };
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

// ------------------------------------------------------------ the people

/** A device: a browser profile with its own storage and passkeys. What its frames say is kept. */
const device = async (label) => {
    const p = await person(label, true);
    // (No step waits for ever: a press on something that is not there fails in the step's own words.)
    p.context.setDefaultTimeout(45000);
    p.said = [];
    /** The sequences the transact plugin said it signed with, in order: [sequence, account]. */
    p.signed = [];
    /** How often the supervisor signed a transaction again for its sequence. */
    p.resigned = 0;
    p.page.on("console", (m) => {
        const text = m.text();
        p.said.push(`console.${m.type()} ${text.slice(0, 240)}`);
        const signed = /Publishing transaction \(sequence (\d+) of ([a-z0-9-]+)\)/.exec(text);
        // (A transaction is made twice for one signing: once to ask the vault for its signature, once to send it. Said once here.)
        if (signed && p.signed[p.signed.length - 1]?.[0] !== Number(signed[1])) p.signed.push([Number(signed[1]), signed[2]]);
        if (text.includes("signed elsewhere; it is signed again") || text.includes("signed elsewhere; the call is made again")) p.resigned += 1;
    });
    return p;
};

/** Brings the account to the device with its key, pasted on the sign-in page (as import-key.mjs does). */
const importKey = async (p, name, key) => {
    const page = p.page;
    await toFirstScreen(page);
    await page.fill("#start-name", name);
    await page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
    await page.click("#btn-create");
    // No passkey on this device: the vault's page says so, with a way back.
    await page.waitForSelector("#cancel:not([hidden])", { timeout: T });
    await page.click("#cancel");
    await page.waitForSelector("#below button", { timeout: T });
    await page.click('#below button:has-text("Sign in with a key file")');
    // A passkey is made for the visitor on the vault's page; then the key is asked for.
    await page.waitForSelector("#import-key", { timeout: 60000 });
    await page.fill("#import-for", name);
    await page.fill("#import-key", toWif(key.pair));
    await page.click("#import-go");
    await carryOn(p, name);
    check((await sessionSub(p)) === name, `the app's session is ${await sessionSub(p)}`);
};

const main = (page) => page.locator("main");
const toasts = async (page) => (await page.locator("[data-sonner-toast]").allInnerTexts()).map((t) => t.replace(/\s+/g, " ").trim());
/** Fills the wallet's Send form. */
const fillSend = async (page, to, amount, memo) => {
    const bar = page.locator('[data-testid="tabbar"]');
    await bar.getByRole("link", { name: "Wallet", exact: true }).click();
    await main(page).locator('[data-testid="actions"]').getByRole("link", { name: "Send", exact: true }).click();
    await page.waitForSelector("#send-to", { timeout: T });
    await page.fill("#send-to", to);
    await page.fill("#send-amount", amount);
    await page.fill("#send-memo", memo);
};
const pressSend = (page) => main(page).getByRole("button", { name: "Send", exact: true }).click();
/** Waits for the toast of a transfer that was applied. */
const sent = (page, timeout = 45000) => page.locator("[data-sonner-toast]").filter({ hasText: "Sent" }).first().waitFor({ timeout });
/** Waits until the wallet shows no toast (the one of the transfer before has gone). */
const quiet = (page) => page.locator("[data-sonner-toast]").first().waitFor({ state: "detached", timeout: 20000 }).catch(() => {});
/** A transfer through the page, from the form to the toast. Returns the sequence it was applied with. */
const transfer = async (p, to, amount, memo) => {
    await quiet(p.page);
    const before = p.signed.length;
    await fillSend(p.page, to, amount, memo);
    await pressSend(p.page);
    await sent(p.page);
    check(p.signed.length > before, "the plugin did not say which sequence it signed with");
    return p.signed[p.signed.length - 1][0];
};

// ------------------------------------------------------------------ run

const K = readableName("rs1"); // the account of the walk: on two devices
const R = readableName("rr1"); // who is paid: the command line's
const O = readableName("ro1"); // the account whose owner key signs (step 6)
accounts(alone ? { O } : { K, R, O });
// (ONLY=6: the accounts and the devices of steps 0 to 5 are not made.)
if (alone) console.log("ONLY=6: step 6 alone; steps 0 to 5 and step 7 are left out, with their accounts and devices, and no token is asked for");
const key = alone ? undefined : heldByKeyFile(K);
if (!alone) cli.account(R);

const a = alone ? undefined : await device("A");
const b = alone ? undefined : await device("B");

await step("0", "the node says its head as a signer needs it, as one packed record: the head's number and time, the block to name with its index and whole id, and the pair the budget for proofs is counted in", a, async () => {
    const r = await headAnswer(a);
    const h = await headOf(r);
    const type = r.headers()["content-type"] ?? "";
    check(type.split(";")[0].trim() === "application/octet-stream", `the head is answered as ${JSON.stringify(type)}`);
    // (Which block the head names is the node's business: a signer takes the index and the id as given.)
    // Every transaction of this walk carries one signature: the chain's limit must cover its check.
    const budget = signatureBudget(h.claimGasLimit, h.claimGasSetup, 1);
    check(budget !== null, `the chain's limit for proofs (${h.claimGasLimit}, setup ${h.claimGasSetup}) does not cover one signature`);
    return `head ${h.headNum} at ${h.headTime}; a signer names block ${h.refBlockNum} by the index ${h.refBlockIndex}${h.isFinal ? ", final" : ""}; the budget for one signature is ${budget}`;
});

await step("1a", `${K}, held by a key file, is brought to device A with its key`, a, async () => {
    await importKey(a, K, key);
    await snap(a, "imported");
    return `in as ${K}`;
});

await step("1b", `${K} accepts psi and claims its welcome in the wallet: a sequenced transaction, and the account's txSequence on the chain is the sequence the plugin signed with`, a, async (page) => {
    check((await txSequence(a, K)) === 0, `a new account's txSequence is ${await txSequence(a, K)}`);
    const before = a.signed.length;
    const at = Number((await head(a)).headTime);
    await claimWelcome(page, { root, psi: PSI });
    check(a.signed.length > before, "the plugin did not say which sequence it signed with");
    const [sequence, account] = a.signed[a.signed.length - 1];
    const chain = await txSequence(a, K);
    check(account === K, `the sequence is ${account}'s`);
    check(chain === sequence, `the chain's txSequence is ${chain}; the plugin signed ${sequence}`);
    // Counted from the head block's time: within a few blocks of the head read just before.
    check(sequence >= at && sequence <= at + 120, `sequence ${sequence} is not near the head's time ${at}`);
    await snap(a, "claimed");
    return `sequence ${sequence} = txSequence; the head's time was ${at}`;
});

let last = 0;
await step("2", `a transfer from the wallet: txSequence advances and equals the sequence the plugin chose`, a, async () => {
    const before = await txSequence(a, K);
    const sequence = await transfer(a, R, "1.0001", "replay walk: one");
    const chain = await txSequence(a, K);
    check(sequence > before, `sequence ${sequence} is not above the last, ${before}`);
    check(chain === sequence, `the chain's txSequence is ${chain}; the plugin signed ${sequence}`);
    last = chain;
    await snap(a, "sent-one");
    return `${before} -> ${chain}`;
});

await step("3", "three transfers one after the other: three rising sequences, all applied", a, async () => {
    const sequences = [];
    for (const [i, amount] of ["0.0101", "0.0102", "0.0103"].entries()) sequences.push(await transfer(a, R, amount, `replay walk: burst ${i + 1}`));
    check(sequences[0] > last && sequences[1] > sequences[0] && sequences[2] > sequences[1], `the sequences are ${last} then ${sequences.join(", ")}`);
    const chain = await txSequence(a, K);
    check(chain === sequences[2], `the chain's txSequence is ${chain}, not the last signed, ${sequences[2]}`);
    last = chain;
    await snap(a, "burst");
    return sequences.join(" < ");
});

await step("4a", `a second device: ${K} is brought to device B with the same key (its own browser profile, its own passkey, its own memory of sequences)`, b, async () => {
    await importKey(b, K, key);
    await b.page.goto(`${APP}/`);
    await b.page.locator('[data-testid="tabbar"]').waitFor({ timeout: 60000 });
    await snap(b, "second-device");
    return `in as ${K}`;
});

await step("4b", "a transfer from each device at the same moment (different amounts): both are applied, and where both chose one sequence the loser was signed again, once, by itself", null, async () => {
    await quiet(a.page);
    await quiet(b.page);
    await fillSend(a.page, R, "0.0201", "replay walk: device A");
    await fillSend(b.page, R, "0.0202", "replay walk: device B");
    const [ai, bi, resignedBefore] = [a.signed.length, b.signed.length, a.resigned + b.resigned];
    await Promise.all([pressSend(a.page), pressSend(b.page)]);
    await Promise.all([sent(a.page), sent(b.page)]);
    const as = a.signed.slice(ai).map((s) => s[0]);
    const bs = b.signed.slice(bi).map((s) => s[0]);
    const resigned = a.resigned + b.resigned - resignedBefore;
    const chain = await txSequence(a, K);
    const collided = as[0] === bs[0];
    check(chain === Math.max(...as, ...bs), `the chain's txSequence is ${chain}; signed: A ${as}, B ${bs}`);
    // Two that chose the same sequence: exactly one of them was signed again.
    if (collided) check(resigned === 1 && as.length + bs.length === 3, `both chose ${as[0]}, and ${resigned} were signed again (A ${as}, B ${bs})`);
    last = chain;
    await snap(a, "two-devices-a");
    await snap(b, "two-devices-b");
    return `A signed ${as.join(" then ")}, B signed ${bs.join(" then ")}; ${collided ? "the same sequence: one was signed again by the supervisor" : "different sequences: neither was refused"}`;
});

await step("5", `device B's push is held while device A sends, twice: B's person reads the plain sentence, presses again, and it is applied`, b, async (page) => {
    await quiet(a.page);
    await quiet(page);
    // Device B's pushes wait here until they are let go, one at a time.
    const held = [];
    let arrived = () => {};
    await b.context.route("**/push_transaction*", async (route) => {
        // (The browser's own question before a request to another origin is not the push.)
        if (route.request().method() !== "POST") return route.continue();
        await new Promise((go) => {
            held.push(go);
            arrived();
        });
        // Sent when it is let go, and the node's answer handed on as it came.
        const response = await route.fetch();
        await route.fulfill({ response });
    });
    const nextHeld = () =>
        Promise.race([
            new Promise((ok) => (held.length ? ok() : (arrived = ok))),
            new Promise((_, no) => setTimeout(() => no(new Error("device B sent no transaction in 60 s")), 60000)),
        ]);
    const bi = b.signed.length;
    await fillSend(page, R, "0.0302", "replay walk: superseded");
    await pressSend(page);
    // B's first push is on its way, held. A sends: its sequence is at least B's.
    await nextHeld();
    const first = b.signed[b.signed.length - 1][0];
    const a1 = await transfer(a, R, "0.0301", "replay walk: A goes first");
    check(a1 >= first, `A's sequence ${a1} is below B's ${first}: B would not be refused`);
    arrived = () => {};
    held.shift()();
    // B is refused, reads the chain's last sequence, signs again with the next: held again. A sends once more.
    await nextHeld();
    const second = b.signed[b.signed.length - 1][0];
    check(second === a1 + 1, `signed again, B chose ${second}; the chain's last was ${a1}`);
    const a2 = await transfer(a, R, "0.0303", "replay walk: A goes first again");
    check(a2 >= second, `A's second sequence ${a2} is below B's ${second}`);
    held.shift()();
    // Refused twice: the person is told, in a sentence.
    const sentence = `Another transaction of ${K} was signed elsewhere a moment ago: try again.`;
    const told = page.getByText("was signed elsewhere a moment ago", { exact: false }).first();
    await told.waitFor({ timeout: 45000 });
    const shown = (await told.innerText()).replace(/\s+/g, " ").trim();
    await snap(b, "the-sentence");
    check(shown.includes(sentence), `the person reads: "${shown}"`);
    check(!/sequence \d+ is not above/.test(await page.locator("body").innerText()), "the node's raw refusal is on the page");
    check((await txSequence(a, K)) === a2, "B's transaction was applied after all");
    await b.context.unroute("**/push_transaction*");
    // They press again: the memory is above the chain's last, and it is applied.
    await quiet(page);
    const signedBefore = b.signed.length;
    if (!(await page.locator("#send-amount").isVisible().catch(() => false))) await fillSend(page, R, "0.0302", "replay walk: superseded");
    else if (!(await page.inputValue("#send-amount"))) await fillSend(page, R, "0.0302", "replay walk: superseded");
    await pressSend(page);
    await sent(page);
    const third = b.signed[b.signed.length - 1][0];
    const chain = await txSequence(a, K);
    check(b.signed.length === signedBefore + 1, `the retry was signed ${b.signed.length - signedBefore} times`);
    check(third > a2 && chain === third, `the retry signed ${third}; A's last was ${a2}; the chain has ${chain}`);
    await snap(b, "retried");
    return `B signed ${b.signed.slice(bi).map((s) => s[0]).join(", ")}; A took ${a1} and ${a2}; B read "${shown}"; the retry, ${third}, was applied`;
});

await step("6", `the owner key's transaction from the sign-in pages (${O}: "Change it to your passkey") is NOT sequenced: the signing key is replaced, and the account's txSequence is what it was`, null, async () => {
    const owner = heldByKeyFile(O);
    const c = await device("C");
    await importKey(c, O, owner);
    const page = c.page;
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${O}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    const before = await txSequence(c, O);
    await page.click("text=Change it to your passkey");
    await page.waitForSelector("#import-key", { timeout: T });
    await page.fill("#import-key", owner.pem);
    await page.click("#import-go");
    await carryOn(c, O);
    const r = await record(c, O);
    check(String(r.active.seq) === "1", `the signing key was not replaced: ${JSON.stringify(r)}`);
    const chain = await txSequence(c, O);
    check(chain === before, `txSequence went from ${before} to ${chain}: a transaction of ${O} used a sequence`);
    await snap(c, "owner-key");
    return `the signing key replaced; txSequence ${before} before and after`;
});

// THE SIGN-UP WITH A PASSKEY. The account is created by the node's sign-up
// service, which signs for it (XSignup/XKeys: another owner's signer). This
// step says what a visitor meets: an account, or the words on the page.
// SIGNUP=0 leaves it out.
if (process.env.SIGNUP !== "0")
    await step("7", "a visitor signs up with a passkey (the sign-up service creates the account)", null, async () => {
        const { signUp } = await import("./signin-lib.mjs");
        const d = await device("D");
        const name = readableName("rn1");
        accounts({ name });
        const refused = [];
        d.page.on("response", async (r) => {
            if (r.status() >= 400 || /finali[sz]e|create/.test(r.url())) refused.push(`${r.status()} ${r.url().slice(0, 100)} ${(await r.text().catch(() => "")).replace(/\s+/g, " ").slice(0, 300)}`);
        });
        await toFirstScreen(d.page);
        try {
            await signUp(d, name);
        } catch (e) {
            await snap(d, "sign-up");
            const text = (await d.page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 400);
            throw new Error(`${e.message.split("\n")[0]}; the page says: "${text}"; the node said: ${refused.slice(-4).join(" | ")}`);
        }
        check((await sessionSub(d)) === name, `the app's session is ${await sessionSub(d)}`);
        await snap(d, "signed-up");
        return `in as ${name}`;
    });

const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length} passed, ${failed.length} failed${failed.length ? ": " + failed.map((r) => r.id).join(", ") : ""}`);
await browser.close();
process.exit(failed.length ? 1 : 0);
