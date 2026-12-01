// The Bitcoin wallet with its keys in the vault, end to end (gofractally/
// psibase#2335, #2334). In Chromium with a virtual passkey, against a
// running node with the vault and the wallet installed
// (tools/vault-demo/install.sh). The Bitcoin network is played by this
// script: requests to the wallet's Esplora servers are answered here, so
// nothing real is spent and nothing is sent anywhere. The wallet's coins are
// followed by BDK (WebAssembly), whose Esplora client asks for blocks
// (/blocks, /block-height/N) and for each address's history by the hash of
// its script (/scripthash/H/txs); those are the routes played below.
//
//   cd packages/user/BtcWallet/ui
//   NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem PLAYWRIGHT_CORE=<dir with node_modules/playwright-core> \
//     yarn node e2e/wallet.mjs <port> [name]
//
// What it holds the wallet to:
//   - a new account's vault is made by its passkey at sign-up, and the
//     wallet opens with addresses derived from the vault's public keys;
//   - a payment from a native SegWit address and one from a Taproot
//     address are signed by the vault with no passkey prompt, and the
//     transactions that are broadcast are valid: each input's signature
//     verifies against the script of the coin it spends;
//   - the recovery phrase is asked of the vault's page, not shown here.
//
// Every step prints "ok" or "FAIL"; the first failure ends the run.
import { createHash } from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

const require = createRequire(import.meta.url);
const { chromium } = createRequire(
    path.join(process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load"), "package.json"),
)("playwright-core");
const btc = require("@scure/btc-signer");
const { hex } = require("@scure/base");
const { secp256k1, schnorr } = require("@noble/curves/secp256k1");

const S = "https";
const rand = () =>
    Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const port = process.argv[2] ?? "8443";
const A = process.argv[3] ?? `bw${rand()}1`;
// The network's host name: each test network has its own (PSIBASE_HOST).
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
const WALLET = `${S}://btcwallet.${root}`;
const VAULT = `${S}://vault.${root}`;
const shots = process.env.SHOTS ?? "/tmp/btcwallet-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, colorScheme: "dark" });
await context.addInitScript(() => {
    if (!navigator.credentials) return;
    for (const m of ["get", "create"]) {
        const orig = navigator.credentials[m].bind(navigator.credentials);
        navigator.credentials[m] = (o) => {
            if (o && o.publicKey && o.uiMode !== "immediate") console.log(`PASSKEY_PROMPT ${m} ${location.host}`);
            return orig(o);
        };
    }
});
const page = await context.newPage();
const log = [];
page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: {
        protocol: "ctap2",
        ctap2Version: "ctap2_1",
        transport: "internal",
        hasResidentKey: true,
        hasUserVerification: true,
        isUserVerified: true,
        hasPrf: true,
        hasLargeBlob: true,
        automaticPresenceSimulation: true,
    },
});

// ------------------------------------------------- the Bitcoin network
// Testnet4 as Esplora tells it: coins this script says exist, and what
// the wallet broadcasts.

const sha256 = (bytes) => createHash("sha256").update(bytes).digest();
const id = (n) => n.toString(16).padStart(64, "0");
const scriptOf = (address) => hex.encode(btc.OutScript.encode(btc.Address(btc.TEST_NETWORK).decode(address)));
const addressOf = (script) => {
    try {
        return btc.Address(btc.TEST_NETWORK).encode(btc.OutScript.decode(hex.decode(script)));
    } catch {
        return undefined;
    }
};
// BDK works out a transaction's id from its bytes, so the transactions here
// are real ones: version, inputs, outputs, locktime.
const PARSE = { allowUnknownOutputs: true, allowUnknownInputs: true, disableScriptCheck: true };
const txidOf = (tx) => hex.encode(sha256(sha256(tx.unsignedTx)).reverse());

// The chain: its real first block (BDK starts every testnet4 wallet's chain
// there and looks for where the server agrees), and made-up ones after.
const TIP = 100000;
const GENESIS = "00000000da84f2bafbbc53dee25a72ae507ff4914b867c565be350b0da8bf043";
const blockHash = (height) => (height === 0 ? GENESIS : hex.encode(sha256(`block ${height}`)));
const blockTime = (height) => Math.floor(Date.now() / 1000) - (TIP - height) * 600;
const block = (height) => ({
    id: blockHash(height),
    height,
    version: 0x20000000,
    timestamp: blockTime(height),
    mediantime: blockTime(height),
    tx_count: 1,
    size: 300,
    weight: 1200,
    merkle_root: hex.encode(sha256(`merkle ${height}`)),
    previousblockhash: height > 0 ? blockHash(height - 1) : null,
    nonce: 0,
    bits: 0x1d00ffff,
    difficulty: 1,
});
const confirmedAt = (height) => ({ confirmed: true, block_height: height, block_hash: blockHash(height), block_time: blockTime(height) });

const someone = { scriptpubkey: "0014" + "ab".repeat(20), scriptpubkey_address: "tb1q4w46h2at4w46h2at4w46h2at4w46h2atqjldwr", value: 500000 };
/** Transactions as Esplora tells them, newest last. */
const txs = [];
/** The output a "txid:vout" names, if a transaction here made it. */
const coinAt = (txid, vout) => txs.find((t) => t.txid === txid)?.vout[vout];
/** A transaction's Esplora form; `prevout` gives the coin an input spends. */
const esploraTx = (tx, status, prevout) => {
    const vin = Array.from({ length: tx.inputsLength }, (_, i) => {
        const input = tx.getInput(i);
        const txid = hex.encode(input.txid);
        return {
            txid,
            vout: input.index,
            prevout: prevout(txid, input.index) ?? null,
            scriptsig: hex.encode(input.finalScriptSig ?? new Uint8Array(0)),
            witness: (input.finalScriptWitness ?? []).map((w) => hex.encode(w)),
            sequence: input.sequence,
            is_coinbase: false,
        };
    });
    const vout = Array.from({ length: tx.outputsLength }, (_, i) => {
        const out = tx.getOutput(i);
        const script = hex.encode(out.script);
        return { scriptpubkey: script, scriptpubkey_address: addressOf(script), value: Number(out.amount) };
    });
    const base = tx.unsignedTx.length;
    const size = tx.isFinal ? hex.decode(tx.hex).length : base;
    return {
        txid: txidOf(tx),
        version: tx.version,
        locktime: tx.lockTime,
        vin,
        vout,
        size,
        weight: base * 3 + size,
        fee: vin.reduce((a, i) => a + (i.prevout?.value ?? 0), 0) - vout.reduce((a, o) => a + o.value, 0),
        status,
    };
};
let next = 0xa1;
/** A confirmed payment of `value` sats to `address`, from someone else. */
const fund = (address, value) => {
    const tx = new btc.Transaction({ version: 2, ...PARSE });
    tx.addInput({ txid: id(next++), index: 0, sequence: 0xfffffffd });
    tx.addOutputAddress(address, BigInt(value), btc.TEST_NETWORK);
    const entry = esploraTx(tx, confirmedAt(99900), () => ({ ...someone, value: value + 300 }));
    txs.push(entry);
    return { txid: entry.txid, vout: 0, value, script: scriptOf(address) };
};
/** The transactions that pay to, or spend from, the script with this SHA-256. */
const touching = (scriptHash) => {
    const is = (script) => script !== undefined && hex.encode(sha256(hex.decode(script))) === scriptHash;
    return txs.filter((t) => t.vout.some((o) => is(o.scriptpubkey)) || t.vin.some((i) => is(i.prevout?.scriptpubkey)));
};
const posted = [];
/** Address lookups asked so far. */
let lookups = 0;
/** While set, address lookups are not answered: the wallet's search stands still. */
let held = null;
const hold = () => {
    let release;
    held = new Promise((r) => (release = r));
    return () => {
        held = null;
        release();
    };
};
const elsewhere = new Set();
/** Requests on testnet4 that this script has no answer for. */
const unplayed = new Set();
// LIVE=1: the real servers answer, and the run stops after looking (it has
// nothing to spend). It shows that the wallet's requests are allowed by
// its content policy and that real answers are read.
const live = !!process.env.LIVE;
if (!live) await context.route(/^https:\/\/(mempool\.space|blockstream\.info)\//, async (route) => {
    const url = new URL(route.request().url());
    // Either of the wallet's testnet4 servers; no other network is asked.
    if (!url.pathname.startsWith("/testnet4/api/")) {
        elsewhere.add(url.origin + url.pathname.split("/").slice(0, 3).join("/"));
        return route.abort();
    }
    const p = url.pathname.replace("/testnet4/api", "");
    // The servers allow any origin to read them, and so must these answers.
    const cors = { "access-control-allow-origin": "*" };
    const text = (b) => route.fulfill({ status: 200, headers: cors, contentType: "text/plain", body: String(b) });
    const json = (b) => route.fulfill({ status: 200, headers: cors, contentType: "application/json", body: JSON.stringify(b) });
    if (p === "/blocks/tip/height") return text(TIP);
    if (p === "/blocks/tip/hash") return text(blockHash(TIP));
    if (p === "/fee-estimates") return json({ 1: 12.3, 2: 12.3, 3: 6.1, 6: 2.004, 144: 1 });
    if (p === "/tx" && route.request().method() === "POST") {
        const raw = route.request().postData();
        posted.push(raw);
        // It joins the mempool: the wallet's next look finds it there.
        const tx = btc.Transaction.fromRaw(hex.decode(raw), PARSE);
        const entry = esploraTx(tx, { confirmed: false }, coinAt);
        txs.push(entry);
        return text(entry.txid);
    }
    let m;
    if ((m = /^\/block-height\/(\d+)$/.exec(p)))
        return Number(m[1]) <= TIP ? text(blockHash(Number(m[1]))) : route.fulfill({ status: 404, headers: cors, body: "Block not found" });
    if ((m = /^\/blocks(?:\/(\d+))?$/.exec(p))) {
        const from = m[1] === undefined ? TIP : Math.min(Number(m[1]), TIP);
        return json(Array.from({ length: Math.min(10, from + 1) }, (_, i) => block(from - i)));
    }
    // Everything in the mempool and the confirmed ones (fewer than a page of 25 here).
    if ((m = /^\/scripthash\/([0-9a-f]{64})\/txs$/.exec(p))) {
        lookups++;
        // A slow server: the search of the wallet waits here.
        if (held) await held;
        return json(touching(m[1]).reverse());
    }
    if ((m = /^\/scripthash\/([0-9a-f]{64})\/txs\/chain\/[0-9a-f]{64}$/.exec(p))) return json([]);
    if ((m = /^\/tx\/([0-9a-f]{64})(\/status)?$/.exec(p))) {
        const t = txs.find((x) => x.txid === m[1]);
        if (t) return json(m[2] ? t.status : t);
    }
    unplayed.add(`${route.request().method()} ${p.replace(/[0-9a-f]{64}/g, "<hash>")}`);
    return route.fulfill({ status: 404, headers: cors, body: "not found" });
});

// ------------------------------------------------------------ the steps

let passed = 0;
const step = async (label, fn) => {
    log.length = 0;
    try {
        const out = await fn();
        passed++;
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        const shot = `${shots}/fail.png`;
        await page.screenshot({ path: shot, fullPage: true }).catch(() => {});
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        console.log(`     at ${page.url()}  (${shot})`);
        const text = await page.locator("body").innerText().catch(() => "");
        console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 500));
        for (const l of log.slice(-20)) console.log("     " + l);
        console.log(`\n${passed} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const T = 45000;
const visible = (sel) => page.locator(sel).first().isVisible().catch(() => false);
const prompts = (host) => log.filter((l) => l.includes("PASSKEY_PROMPT") && (!host || l.includes(host))).length;
const shot = (name) => page.screenshot({ path: `${shots}/${name}.png`, fullPage: true });

/** Through the sign-in page to the wallet, doing each thing a visitor would once. */
const enter = async (name) => {
    await page.goto(`${WALLET}/`);
    const host = new URL(WALLET).host;
    const did = [];
    const once = async (what, run) => {
        if (did.includes(what)) return;
        did.push(what);
        await run();
    };
    const end = Date.now() + 90000;
    for (;;) {
        if (Date.now() > end) throw new Error(`did not reach the wallet; did: ${did.join(", ") || "nothing"}`);
        if (new URL(page.url()).host === host && !(await visible("#signin"))) return;
        if ((await visible("#view-welcome:not([hidden]) #start-name")) && !did.includes("start")) {
            await once("start", async () => {
                await page.fill("#start-name", name);
                await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
            });
        } else if (await visible(`#acct-list button:has-text("${name}")`)) {
            await once("choose", () => page.click(`#acct-list button:has-text("${name}")`));
        } else if (await visible('#view-welcome:not([hidden]) #notice:has-text("There is no account called")')) {
            // Not an account yet: a first account is signed up for with the
            // provider's button under "New here?", then the username the
            // provider's handle proposes, then its passkey.
            await once("provider", () => page.click("#start-providers button >> nth=0"));
        } else if (await visible("#login")) {
            await once("provider-page", async () => {
                await page.fill("#login", name);
                await page.click("#approve");
            });
        } else if (await visible("#acct-name-form:not([hidden]) #acct-create:not([disabled])")) {
            await once("create", () => page.click("#acct-create"));
        }
        await page.waitForTimeout(300);
    }
};

const receiveAddress = async () => {
    await page.goto(`${WALLET}/receive`);
    await page.getByTestId("receive-address").waitFor({ timeout: T });
    return (await page.getByTestId("receive-address").innerText()).replace(/\s+/g, "");
};

/** Satoshis as the wallet writes a BTC figure. */
const btcText = (sats) => {
    const frac = (sats % 100000000n).toString().padStart(8, "0").replace(/0+$/, "");
    return `${sats / 100000000n}${frac ? `.${frac}` : ""}`;
};

/** Pays `amount` to `to` from the wallet as it stands; gives the broadcast transaction. */
const pay = async (to, amount) => {
    const before = posted.length;
    await page.goto(`${WALLET}/send`);
    await page.getByLabel("To", { exact: true }).fill(to);
    await page.getByLabel("Amount", { exact: true }).fill(amount);
    await page.getByRole("button", { name: "Review" }).click();
    await page.getByTestId("review-outputs").waitFor({ timeout: T });
    await page.getByTestId("confirm-send").click();
    await page.getByTestId("sent").waitFor({ timeout: T });
    check(posted.length === before + 1, `${posted.length - before} transactions were broadcast`);
    return btc.Transaction.fromRaw(hex.decode(posted[posted.length - 1]), { allowUnknownOutputs: true });
};

// The servers do not answer until the wallet has been looked at as it is
// before its first search is done.
const release = live ? () => {} : hold();
await step(`${A} signs up and opens the wallet: the passkey that made the account made its vault, and the wallet opens with nothing more asked`, async () => {
    await enter(A);
    await page.getByTestId(live ? "balance" : "looking").first().waitFor({ timeout: T });
    check(prompts(`btcwallet.${root}`) === 0, "the wallet's own page asked for a passkey");
});

if (!live) {
    await step("while the wallet is searched for the first time it is all there to use, says it is still looking, shows no balance of zero, and does not send; then what the search found fills in", async () => {
        // From the wallet's page starting to load to its being usable.
        const usable = Math.round(await page.evaluate(() => performance.now()));
        await page.getByText("Looking for your payments…").first().waitFor({ timeout: T });
        await page.getByText("Checking your Standard addresses (step 1 of 2)").first().waitFor({ timeout: T });
        check((await page.getByTestId("balance").count()) === 0, "a balance is shown before the wallet has been searched");
        check((await page.getByText("No activity yet").count()) === 0, "the wallet says it has no activity before it has been searched");
        await shot("2-looking");
        // Receive: an address at once, made from the public key.
        await page.getByRole("link", { name: "Receive" }).first().click();
        await page.getByTestId("receive-address").waitFor({ timeout: T });
        const address = (await page.getByTestId("receive-address").innerText()).replace(/\s+/g, "");
        check(/^tb1q[0-9a-z]{38}$/.test(address), `the address is ${address}`);
        await page.getByText("Still checking which of your addresses have been used").waitFor({ timeout: T });
        await shot("2-looking-receive");
        // Send: there, and closed with the reason.
        await page.goBack();
        await page.getByRole("link", { name: "Send" }).first().click();
        await page.getByText("You can send in a moment").waitFor({ timeout: T });
        await page.getByLabel("To", { exact: true }).fill("tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx");
        await page.getByLabel("Amount", { exact: true }).fill("0.0001");
        check(await page.getByRole("button", { name: "Review" }).isDisabled(), "a payment can be reviewed before the wallet has been searched");
        // Settings and the network menu.
        await page.getByRole("link", { name: "Settings" }).first().click();
        await page.getByRole("button", { name: /Show recovery phrase/ }).waitFor({ timeout: T });
        check(await page.getByRole("combobox", { name: "Network" }).isEnabled(), "the network cannot be changed");
        await page.getByRole("link", { name: "Wallet", exact: true }).first().click();
        await page.getByTestId("looking").first().waitFor({ timeout: T });
        check(lookups > 0, "the search had not begun");
        // The servers answer: the search ends and says what it found.
        const from = Date.now();
        release();
        await page.getByTestId("balance").waitFor({ timeout: T });
        await page.getByText("No activity yet").waitFor({ timeout: T });
        check((await page.getByTestId("looking").count()) === 0, "the wallet still says it is looking");
        check(log.filter((l) => l.startsWith("[pageerror]")).length === 0, `errors: ${log.filter((l) => l.startsWith("[pageerror]")).join(" | ")}`);
        await shot("2-empty-wallet");
        return `usable ${usable} ms after its page began to load; ${lookups} lookups; found ${Date.now() - from} ms after the servers answered`;
    });
} else release();

if (live) {
    await step("against the real servers: testnet4, mainnet and signet each give an empty wallet and an address of the right kind, with no error", async () => {
        const seen = [];
        for (const [name, prefix] of [["Signet", "tb1q"], ["Bitcoin", "bc1q"], ["Testnet4", "tb1q"]]) {
            await page.goto(`${WALLET}/`);
            await page.getByTestId("balance").waitFor({ timeout: T });
            await page.getByRole("combobox", { name: "Network" }).click();
            await page.locator('[role="option"]', { hasText: name }).first().click();
            await page.getByTestId("balance").waitFor({ timeout: T });
            await page.getByText("No activity yet").waitFor({ timeout: T });
            const address = await receiveAddress();
            check(address.startsWith(prefix), `${name}: the address is ${address}`);
            seen.push(`${name} ${address.slice(0, 12)}…`);
            await shot(`live-${name.toLowerCase()}`);
        }
        const errors = log.filter((l) => l.startsWith("[pageerror]") || /Content Security Policy|Failed to fetch/.test(l));
        check(errors.length === 0, `errors: ${errors.join(" | ")}`);
        return seen.join("; ");
    });
    console.log(`\n${passed} passed, 0 failed (live: looked only)`);
    await browser.close();
    process.exit(0);
}

let segwit;
let coin;
/** What the SegWit payment returns to the wallet. */
let change = 0n;
await step("the wallet shows a native SegWit testnet address made from the vault's public key, and sees a payment to it", async () => {
    segwit = await receiveAddress();
    check(/^tb1q[0-9a-z]{38}$/.test(segwit), `the address is ${segwit}`);
    await shot("3-receive");
    coin = fund(segwit, 150000);
    await page.goto(`${WALLET}/`);
    await page.getByTestId("balance").getByText("0.0015").waitFor({ timeout: T });
    check(prompts() === 0, "looking at the wallet asked for the passkey");
    // Funds have arrived: the wallet says to write the recovery phrase down.
    await page.getByTestId("backup-reminder").waitFor({ timeout: T });
    await shot("4-funded");
    return segwit;
});

await step("a SegWit payment is signed by the vault without a prompt, and the broadcast transaction's signature is valid for the coin it spends", async () => {
    const tx = await pay("tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx", "0.0005");
    check(prompts() === 0, `signing asked for the passkey ${prompts()} times`);
    check(tx.inputsLength === 1, `${tx.inputsLength} inputs`);
    const input = tx.getInput(0);
    check(hex.encode(input.txid) === coin.txid, "it spends some other coin");
    const [signature, publicKey] = input.finalScriptWitness;
    check(btc.p2wpkh(publicKey, btc.TEST_NETWORK).address === segwit, "the witness's key is not the address's");
    // BIP143, from the transaction as broadcast and the coin's own script and value.
    const digest = tx.preimageWitnessV0(0, btc.p2pkh(publicKey, btc.TEST_NETWORK).script, btc.SigHash.ALL, BigInt(coin.value));
    const der = signature.slice(0, -1);
    check(signature[signature.length - 1] === btc.SigHash.ALL, "the signature is not SIGHASH_ALL");
    check(secp256k1.verify(secp256k1.Signature.fromDER(der), digest, publicKey, { lowS: true }), "the signature does not verify");
    const outs = Array.from({ length: tx.outputsLength }, (_, i) => `${tx.getOutputAddress(i, btc.TEST_NETWORK)}=${tx.getOutput(i).amount}`);
    check(outs[0] === "tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx=50000", `outputs: ${outs}`);
    // The rest, less the fee, comes back to one of the wallet's own addresses.
    check(tx.outputsLength === 2, `${tx.outputsLength} outputs`);
    change = tx.getOutput(1).amount;
    check(change > 95000n && change < 100000n, `the change is ${change}`);
    check(tx.getInput(0).sequence === 0xfffffffd, "the payment does not signal that it can be replaced");
    await shot("5-sent");
    return `txid ${tx.id.slice(0, 16)}…, ${tx.vsize} vB, outputs ${outs.join(", ")}`;
});

await step("a Taproot payment is signed by the vault with the tweaked key, and the broadcast transaction's signature is valid", async () => {
    // The kind of address is chosen where an address is shown.
    await page.goto(`${WALLET}/receive`);
    await page.getByTestId("receive-address").waitFor({ timeout: T });
    await page.getByText("Taproot", { exact: true }).first().click();
    await page.waitForFunction(() => document.querySelector('[data-testid="receive-address"]')?.textContent?.startsWith("tb1p"), null, { timeout: T });
    const taproot = (await page.getByTestId("receive-address").innerText()).replace(/\s+/g, "");
    check(/^tb1p[0-9a-z]{58}$/.test(taproot), `the address is ${taproot}`);
    // Taproot is now the kind in use, so its coin is the one spent.
    const tcoin = fund(taproot, 300000);
    await page.goto(`${WALLET}/`);
    // One balance: the SegWit payment's change and the Taproot coin together.
    await page.getByTestId("balance").getByText(btcText(change + 300000n)).waitFor({ timeout: T });
    const tx = await pay("tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx", "0.0004");
    check(prompts() === 0, `signing asked for the passkey ${prompts()} times`);
    check(tx.inputsLength === 1 && hex.encode(tx.getInput(0).txid) === tcoin.txid, "it does not spend the Taproot coin alone");
    const witness = tx.getInput(0).finalScriptWitness;
    check(witness.length === 1 && witness[0].length === 64, `the witness is ${witness.map((w) => w.length)}`);
    // BIP341 key path: the message from the transaction as broadcast, the
    // key from the address itself.
    const outputKey = btc.Address(btc.TEST_NETWORK).decode(taproot).pubkey;
    const message = tx.preimageWitnessV1(0, [hex.decode(tcoin.script)], btc.SigHash.DEFAULT, [BigInt(tcoin.value)]);
    check(schnorr.verify(witness[0], message, outputKey), "the signature does not verify");
    return `${taproot.slice(0, 18)}…, txid ${tx.id.slice(0, 16)}…`;
});

await step("the recovery phrase is asked of the vault, which names this wallet; it is not on the wallet's page", async () => {
    await page.goto(`${WALLET}/settings`);
    await page.getByRole("button", { name: /Show recovery phrase/ }).click();
    await page.waitForURL((u) => u.origin === VAULT, { timeout: T });
    await page.waitForFunction(() => document.getElementById("lede")?.textContent?.includes("asks to show"), null, { timeout: T });
    const asks = await page.locator("#lede").innerText();
    check(asks.includes("btcwallet asks to show you the recovery phrase") && asks.includes('"bitcoin"'), `the vault says: ${asks}`);
    await page.click("#act");
    await page.waitForSelector("#phrase:not([hidden])", { timeout: T });
    check((await page.locator("#words li").count()) === 24, "24 words are not shown");
    await shot("6-vault-phrase");
});

await step("an existing wallet is brought in by typing its phrase on the vault's page, and opens with the addresses every wallet gives for those words", async () => {
    await page.goto(`${WALLET}/settings`);
    await page.getByTestId("import-wallet").click();
    await page.waitForURL((u) => u.origin === VAULT, { timeout: T });
    await page.waitForFunction(() => document.getElementById("lede")?.textContent?.includes("asks to use keys"), null, { timeout: T });
    check((await page.locator("#lede").innerText()).includes("btcwallet asks to use keys you already have"), "the vault does not say who asks");
    await page.click("#act");
    await page.waitForSelector("#import:not([hidden])", { timeout: T });
    // The phrase of BIP84's test vectors.
    await page.fill("#import-words", "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about");
    await page.click('#import button[type="submit"]');
    await page.waitForURL((u) => u.origin === WALLET, { timeout: T });
    await page.getByText("Imported wallet 1").first().waitFor({ timeout: T });
    await page.waitForFunction(() => localStorage.getItem("btcwallet.wallet") === "imported/1", null, { timeout: T });
    await shot("7-wallets");
    // Taproot is the account left open by the step before: BIP86's
    // address for these words; then BIP84's.
    const taproot = await receiveAddress();
    check(taproot === "tb1p8wpt9v4frpf3tkn0srd97pksgsxc5hs52lafxwru9kgeephvs7rqlqt9zj", `the imported wallet's first Taproot address is ${taproot}`);
    await page.getByText("Standard", { exact: true }).first().click();
    await page.waitForFunction(() => document.querySelector('[data-testid="receive-address"]')?.textContent?.startsWith("tb1q"), null, { timeout: T });
    const address = (await page.getByTestId("receive-address").innerText()).replace(/\s+/g, "");
    check(address === "tb1q6rz28mcfaxtmd6v789l9rrlrusdprr9pqcpvkl", `the imported wallet's first SegWit address is ${address}`);
    // The account's own wallet is still there, with the address it had.
    await page.goto(`${WALLET}/settings`);
    await page.getByText("This vault's wallet").first().click();
    await page.waitForFunction(() => localStorage.getItem("btcwallet.wallet") === "bitcoin", null, { timeout: T });
    const own = await receiveAddress();
    check(own !== address && !/\s/.test(await page.getByTestId("receive-address").innerText()), "the account's own wallet shows the imported one's address, or an address with spaces in it");
    return address;
});

check(elsewhere.size === 0, `the wallet asked servers this script does not play: ${[...elsewhere]}`);
check(unplayed.size === 0, `the wallet asked for what this script does not answer: ${[...unplayed]}`);
console.log(`\n${passed} passed, 0 failed`);
await browser.close();
