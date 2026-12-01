// The Bitcoin wallet with its keys in the vault, end to end (gofractally/
// psibase#2335, #2334). In Chromium with a virtual passkey, against a
// running node with the vault and the wallet installed
// (tools/vault-demo/install.sh). The Bitcoin network is played by this
// script: requests to the wallet's Esplora servers are answered here, so
// nothing real is spent and nothing is sent anywhere.
//
//   cd packages/user/BtcWallet/ui
//   NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem PLAYWRIGHT_CORE=<dir with node_modules/playwright-core> \
//     yarn node e2e/wallet.mjs <port> [name]
//
// What it holds the wallet to:
//   - a new account is led to make its vault, and comes back to a wallet
//     with addresses derived from the vault's public keys;
//   - a payment from a native SegWit address and one from a Taproot
//     address are signed by the vault with no passkey prompt, and the
//     transactions that are broadcast are valid: each input's signature
//     verifies against the script of the coin it spends;
//   - the recovery phrase is asked of the vault's page, not shown here.
//
// Every step prints "ok" or "FAIL"; the first failure ends the run.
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
const root = `psibase.localhost:${port}`;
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

const id = (n) => n.toString(16).padStart(64, "0");
const scriptOf = (address) => hex.encode(btc.OutScript.encode(btc.Address(btc.TEST_NETWORK).decode(address)));
const someone = { scriptpubkey: "0014" + "ab".repeat(20), scriptpubkey_address: "tb1q40x7ehvt0p2ykl5m3xcqcj8sk9unwnp5sgkwmc", value: 500000 };
const txs = [];
let next = 0xa1;
/** A confirmed payment of `value` sats to `address`, from someone else. */
const fund = (address, value) => {
    const txid = id(next++);
    txs.push({
        txid, version: 2, locktime: 0, size: 222, weight: 561, fee: 300,
        status: { confirmed: true, block_height: 99900, block_time: Math.floor(Date.now() / 1000) - 7200 },
        vin: [{ txid: id(0xeee), vout: 0, prevout: someone, sequence: 0xfffffffd, is_coinbase: false }],
        vout: [{ scriptpubkey: scriptOf(address), scriptpubkey_address: address, value }],
    });
    return { txid, vout: 0, value, script: scriptOf(address) };
};
const posted = [];
const elsewhere = new Set();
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
    const json = (b) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(b) });
    if (p === "/blocks/tip/height") return route.fulfill({ status: 200, body: "100000" });
    if (p === "/fee-estimates") return json({ 1: 12.3, 2: 12.3, 3: 6.1, 6: 2.004, 144: 1 });
    if (p === "/tx" && route.request().method() === "POST") {
        const raw = route.request().postData();
        posted.push(raw);
        return route.fulfill({ status: 200, body: btc.Transaction.fromRaw(hex.decode(raw)).id });
    }
    let m;
    if ((m = /^\/address\/([^/]+)\/txs/.exec(p)))
        return json(txs.filter((t) => t.vout.some((o) => o.scriptpubkey_address === m[1])));
    if ((m = /^\/address\/([^/]+)\/utxo$/.exec(p)))
        return json(txs.flatMap((t) => t.vout.flatMap((o, i) => (o.scriptpubkey_address === m[1] ? [{ txid: t.txid, vout: i, value: o.value, status: t.status }] : []))));
    if ((m = /^\/address\/([^/]+)$/.exec(p))) {
        const mine = txs.filter((t) => t.vout.some((o) => o.scriptpubkey_address === m[1]));
        const sum = mine.reduce((a, t) => a + t.vout.filter((o) => o.scriptpubkey_address === m[1]).reduce((b, o) => b + o.value, 0), 0);
        return json({
            address: m[1],
            chain_stats: { funded_txo_count: mine.length, funded_txo_sum: sum, spent_txo_count: 0, spent_txo_sum: 0, tx_count: mine.length },
            mempool_stats: { funded_txo_count: 0, funded_txo_sum: 0, spent_txo_count: 0, spent_txo_sum: 0, tx_count: 0 },
        });
    }
    return route.fulfill({ status: 404, body: "not found" });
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
const prompts = () => log.filter((l) => l.includes("PASSKEY_PROMPT")).length;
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
                await page.click("#btn-create");
            });
        } else if (await visible(`#acct-list button:has-text("${name}")`)) {
            await once("choose", () => page.click(`#acct-list button:has-text("${name}")`));
        } else if (await visible("#acct-providers button")) {
            await once("provider", () => page.click("#acct-providers button >> nth=0"));
        } else if (await visible("#login")) {
            await once("provider-page", async () => {
                await page.fill("#login", name);
                await page.click("#approve");
            });
        }
        await page.waitForTimeout(300);
    }
};

const receiveAddress = async () => {
    await page.goto(`${WALLET}/receive`);
    await page.getByTestId("receive-address").waitFor({ timeout: T });
    return (await page.getByTestId("receive-address").innerText()).replace(/\s+/g, "");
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

await step(`${A} signs up and opens the wallet: it asks for a vault, the vault is made on its own page, and the wallet opens`, async () => {
    await enter(A);
    const toVault = page.getByRole("link", { name: "Create vault" }).or(page.getByRole("button", { name: "Create vault" })).first();
    await toVault.waitFor({ timeout: T });
    await shot("1-needs-vault");
    await toVault.click();
    await page.waitForURL((u) => u.origin === VAULT, { timeout: T });
    await page.click("#act");
    await page.waitForURL((u) => u.origin === WALLET, { timeout: T });
    await page.getByTestId("balance").waitFor({ timeout: T });
    await shot("2-empty-wallet");
});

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
    // A larger coin than the SegWit one, so that it is the one spent.
    const tcoin = fund(taproot, 300000);
    await page.goto(`${WALLET}/`);
    // One balance: the SegWit coin (which this script's network still
    // shows unspent) and the Taproot one together.
    await page.getByTestId("balance").getByText("0.0045").waitFor({ timeout: T });
    const tx = await pay("tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx", "0.0004");
    check(prompts() === 0, `signing asked for the passkey ${prompts()} times`);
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
    await page.waitForSelector("#import:not([hidden])", { timeout: T });
    check((await page.locator("#lede").innerText()).includes("btcwallet asks to use keys you already have"), "the vault does not say who asks");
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
console.log(`\n${passed} passed, 0 failed`);
await browser.close();
