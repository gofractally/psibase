// The Bitcoin app IN THE DOCK, end to end: a person's own wallet and the
// bridge as one app (gofractally/psibase#2335). In Chromium with a virtual
// passkey, against a running chain that has the app, the Bitcoin relay and
// the signing app deployed and the bridge set up (tests/walk.sh does that
// and then runs this; `tools/check-app bitcoin` is the short way).
//
// It does what a new person does: makes an account at the network's landing
// page, adds the app from the store, and uses it inside the network's home
// page. EVERY CHECK IS OF WHAT THE PAGE SHOWS (or of the Bitcoin transaction
// the page broadcast); beside each is the fault that would make it fail.
//
// WHAT IS PLAYED HERE, and by whom. Nothing real is spent and no Bitcoin
// node or public server is reached:
//   - THE BITCOIN NETWORK is regtest, made by tests/bitcoin.py: its blocks
//     are mined by tests/side.sh (real proof of work at regtest's target),
//     and a "broadcast" is side.sh putting a transaction in a block.
//   - THE WALLET'S BITCOIN SERVER (Esplora, for Regtest: 127.0.0.1:3002) is
//     this script: the wallet's requests are answered below from that same
//     chain, the coin this script says the wallet was paid, and what the
//     wallet broadcasts.
//   - WHOEVER PUBLISHES PROOFS AND MAKES BATCHES (anyone may) is side.sh, as
//     the account `publisher`.
// What is NOT played: the chain (a real node), the relay's check of every
// header, the bridge's check of every proof, the three providers (their
// real daemons, each with a secret of its own), the vault (it signs the
// wallet's payment), the dock, the store, the app's client plugin.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> SHOTS=<dir> \
//   SIDE=<tests/side.sh> BITCOIN_STATE=<the chain file of bitcoin.py> APP_MODULES=<site/> \
//   yarn node bitcoin-browser.mjs <port>      (from site/, beside a copy of Home's e2e lib.mjs)
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";

import { HOME, T, carryOn, check, done, frameOf, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const require = createRequire(path.join(process.env.APP_MODULES ?? process.cwd(), "package.json"));
const btc = require("@scure/btc-signer");
const { hex } = require("@scure/base");
const { secp256k1 } = require("@noble/curves/secp256k1");
const { HDKey } = require("@scure/bip32");

const APP = "btc";
const alice = `bt${rand()}`;
const REGTEST = { bech32: "bcrt", pubKeyHash: 0x6f, scriptHash: 0xc4, wif: 0xef };

// ------------------------------------------------------- the chain's side

/** One step of tests/side.sh: its line of JSON. */
const side = (...args) => JSON.parse(execFileSync("bash", [process.env.SIDE, ...args], { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] }).trim().split("\n").pop());
/** The simulated Bitcoin chain as bitcoin.py keeps it: its blocks' ids, by height. */
const chain = () => JSON.parse(fs.readFileSync(process.env.BITCOIN_STATE, "utf8")).map((b) => b.id);

// ------------------------------------------------- the wallet's Esplora

const sha256 = (bytes) => createHash("sha256").update(bytes).digest();
const id = (n) => n.toString(16).padStart(64, "0");
const scriptOf = (address) => hex.encode(btc.OutScript.encode(btc.Address(REGTEST).decode(address)));
const addressOf = (script) => {
    try {
        return btc.Address(REGTEST).encode(btc.OutScript.decode(hex.decode(script)));
    } catch {
        return undefined;
    }
};
const PARSE = { allowUnknownOutputs: true, allowUnknownInputs: true, disableScriptCheck: true };
const txidOf = (tx) => hex.encode(sha256(sha256(tx.unsignedTx)).reverse());

// THE TWO NETWORKS THE WALK LOOKS AT. BDK starts a wallet's chain at the network's real first block and looks for
// where the server agrees, so height 0 is that block on each.
//   Regtest: the blocks side.sh mined (the same ids the relay has).
//   Testnet4: the wallet's first network, looked at for a moment and never used: a chain of made-up blocks, and
//   no transaction of anybody's.
const REGTEST_GENESIS = "0f9188f13cb7b2c71f2a335e3a4fc328bf5beb436012afca590b1a11466e2206";
const TESTNET4_GENESIS = "00000000da84f2bafbbc53dee25a72ae507ff4914b867c565be350b0da8bf043";
const tip = () => chain().length - 1;
const blockHash = (height) => (height === 0 ? REGTEST_GENESIS : chain()[height]);
const blockTime = (height) => Math.floor(Date.now() / 1000) - (tip() - height) * 600 - 600;
const blockOf = (net, height) => ({
    id: net.hash(height),
    height,
    version: 0x20000000,
    timestamp: net.time(height),
    mediantime: net.time(height),
    tx_count: 1,
    size: 300,
    weight: 1200,
    merkle_root: hex.encode(sha256(`merkle ${height}`)),
    previousblockhash: height > 0 ? net.hash(height - 1) : null,
    nonce: 0,
    bits: 0x207fffff,
    difficulty: 1,
});
const confirmedAt = (height) => ({ confirmed: true, block_height: height, block_hash: blockHash(height), block_time: blockTime(height) });
const someone = { scriptpubkey: "0014" + "ab".repeat(20), scriptpubkey_address: addressOf("0014" + "ab".repeat(20)), value: 500000 };
/** Transactions as Esplora tells them, newest last. */
const txs = [];
/**
 * Coins of BEFORE THIS RUN: outputs the bridge held when the walk began, on a chain that stays up (what an earlier
 * walk left it), which a payout may spend beside this run's deposit. Their values are the bridge's own plan's
 * (side.sh gather); a real Esplora knows every coin, and says no transaction's fee without them.
 */
const before = new Map();
const coinAt = (txid, vout) => txs.find((t) => t.txid === txid)?.vout[vout] ?? before.get(`${txid}:${vout}`);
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
/** A confirmed payment of `value` sats to `address`, from someone else, one block below the tip. */
const fund = (address, value) => {
    const tx = new btc.Transaction({ version: 2, ...PARSE });
    tx.addInput({ txid: id(0xa1), index: 0, sequence: 0xfffffffd });
    tx.addOutputAddress(address, BigInt(value), REGTEST);
    const entry = esploraTx(tx, confirmedAt(tip() - 1), () => ({ ...someone, value: value + 300 }));
    txs.push(entry);
    return { txid: entry.txid, vout: 0, value, script: scriptOf(address) };
};
const touching = (scriptHash) => {
    const is = (script) => script !== undefined && hex.encode(sha256(hex.decode(script))) === scriptHash;
    return txs.filter((t) => t.vout.some((o) => is(o.scriptpubkey)) || t.vin.some((i) => is(i.prevout?.scriptpubkey)));
};
/** What the wallet broadcast, as hex. */
const posted = [];
const elsewhere = new Set();
const unplayed = new Set();

const a = await person({ width: 1280, height: 1000 });
const { context } = a;
// THE OLDER SUPERVISOR FRAME. A page that calls `getSupervisor()` puts a frame of supervisor.<root> under itself
// and asks it; a page that reaches its own client plugin asks the dock (or, at its own address, frames
// supervisor's /host.html and nothing else of it). Every frame the app's own pages load from supervisor's host,
// other than that one page, is noted here.
const older = [];
context.on("request", (request) => {
    try {
        if (!request.isNavigationRequest()) return;
        const above = request.frame().parentFrame();
        if (!above) return;
        const to = new URL(request.url());
        if (new URL(above.url()).host === `${APP}.${root}` && to.host === `supervisor.${root}` && to.pathname !== "/host.html") older.push(to.pathname);
    } catch {
        // (A frame that went away while it was looked at.)
    }
});
// Every request for a passkey, by any page or frame of this browser, is heard.
await context.addInitScript(() => {
    const get = navigator.credentials?.get?.bind(navigator.credentials);
    if (get)
        navigator.credentials.get = (o) => {
            if (o && o.publicKey && o.mediation !== "conditional") console.log(`PASSKEY_PROMPT at=${location.host}`);
            return get(o);
        };
});
/** A network as its Esplora server tells it: answers one request. `net`: tip(), hash(height), time(height), txs, and whether it takes a broadcast. */
const esplora = (net) => async (route, p) => {
    const cors = { "access-control-allow-origin": "*" };
    const text = (b) => route.fulfill({ status: 200, headers: cors, contentType: "text/plain", body: String(b) });
    const json = (b) => route.fulfill({ status: 200, headers: cors, contentType: "application/json", body: JSON.stringify(b) });
    const TIP = net.tip();
    if (p === "/blocks/tip/height") return text(TIP);
    if (p === "/blocks/tip/hash") return text(net.hash(TIP));
    if (p === "/fee-estimates") return json({ 1: 2.5, 2: 2.5, 3: 2, 6: 1.5, 144: 1 });
    if (p === "/tx" && route.request().method() === "POST" && net.takes) {
        const raw = route.request().postData();
        posted.push(raw);
        // It joins the mempool: the wallet's next look finds it there.
        net.txs.push(esploraTx(btc.Transaction.fromRaw(hex.decode(raw), PARSE), { confirmed: false }, coinAt));
        return text(net.txs[net.txs.length - 1].txid);
    }
    let m;
    if ((m = /^\/block-height\/(\d+)$/.exec(p))) return Number(m[1]) <= TIP ? text(net.hash(Number(m[1]))) : route.fulfill({ status: 404, headers: cors, body: "Block not found" });
    if ((m = /^\/blocks(?:\/(\d+))?$/.exec(p))) {
        const from = m[1] === undefined ? TIP : Math.min(Number(m[1]), TIP);
        return json(Array.from({ length: Math.min(10, from + 1) }, (_, i) => blockOf(net, from - i)));
    }
    if ((m = /^\/scripthash\/([0-9a-f]{64})\/txs$/.exec(p))) return json(net.txs === txs ? touching(m[1]).reverse() : []);
    if ((m = /^\/scripthash\/([0-9a-f]{64})\/txs\/chain\/[0-9a-f]{64}$/.exec(p))) return json([]);
    if ((m = /^\/tx\/([0-9a-f]{64})(\/status)?$/.exec(p))) {
        const t = net.txs.find((x) => x.txid === m[1]);
        if (t) return json(m[2] ? t.status : t);
    }
    unplayed.add(`${net.name} ${route.request().method()} ${p.replace(/[0-9a-f]{64}/g, "<hash>")}`);
    return route.fulfill({ status: 404, headers: cors, body: "not found" });
};
const regtest = esplora({ name: "regtest", tip, hash: blockHash, time: blockTime, txs, takes: true });
const T4_TIP = 100000;
const testnet4 = esplora({
    name: "testnet4",
    tip: () => T4_TIP,
    hash: (height) => (height === 0 ? TESTNET4_GENESIS : hex.encode(sha256(`block ${height}`))),
    time: (height) => Math.floor(Date.now() / 1000) - (T4_TIP - height) * 600,
    txs: [],
    takes: false,
});
await context.route(/^http:\/\/127\.0\.0\.1:3002\//, (route) => regtest(route, new URL(route.request().url()).pathname));
await context.route(/^https:\/\/(mempool\.space|blockstream\.info)\//, (route) => {
    const url = new URL(route.request().url());
    // Either of the wallet's Testnet4 servers; no other public network is asked.
    if (!url.pathname.startsWith("/testnet4/api/")) {
        elsewhere.add(url.origin + url.pathname.split("/").slice(0, 3).join("/"));
        return route.abort();
    }
    return testnet4(route, url.pathname.replace("/testnet4/api", ""));
});
/** A transaction the wallet's server knows is now in the block at `height`. */
const confirm = (txid, height) => {
    const t = txs.find((x) => x.txid === txid);
    check(t, `the server does not know ${txid}`);
    t.status = confirmedAt(height);
};

// ------------------------------------------------------------ the page

const { page } = a;
/** A picture of the tab, once what just changed has settled (a button that was just enabled fades in). */
const shot = async (name) => {
    await page.waitForTimeout(400);
    await page.screenshot({ path: `${shots}/${name}.png` });
};
const prompts = () => a.log.filter((l) => l.includes("PASSKEY_PROMPT")).length;
const atHome = async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account)) === alice;
/** The app's frame in the dock. */
const app = () => {
    const f = frameOf(page, APP);
    check(f, "the dock has no frame of the Bitcoin app");
    return f;
};
const text = async (locator) => ((await locator.innerText().catch(() => "")) ?? "").replace(/\s+/g, " ").trim();
/** Waits until `read()` gives `want` (a string, or a test of one). What it gave last is the failure. */
const shows = async (what, read, want, ms = T) => {
    const ok = (have) => (typeof want === "string" ? have === want : want(have));
    const end = Date.now() + ms;
    let have;
    for (;;) {
        have = await read().catch((e) => `(${e.message.split("\n")[0]})`);
        if (ok(have)) return have;
        if (Date.now() > end) throw new Error(`${what}: the page shows "${have}"${typeof want === "string" ? `, not "${want}"` : ""}`);
        await page.waitForTimeout(250);
    }
};
/**
 * The WALLET looks at Bitcoin again: its own Refresh button. NOTHING OF THE BRIDGE IS ASKED BY IT. What the Bridge
 * part shows of the chain (what is held, a withdrawal's progress, whether a deposit is credited, the relay's newest
 * block) is the answer of the app's live queries, which follows the chain by itself: the checks of those press nothing.
 */
const refresh = async () => {
    await app().getByTestId("tab-bridge").click();
    await app().getByTestId("refresh").click();
};
const held = () => text(app().getByTestId("bridge-held"));
const relay = () => text(app().getByTestId("relay"));
const inProgress = async () => {
    const f = app();
    if (await f.getByTestId("nothing-in-progress").isVisible().catch(() => false)) return [];
    // (Each row as its three parts say it: what, how much, how far. A row's own button is not part of that.)
    return f.locator('[data-testid="in-progress"] li').evaluateAll((rows) => rows.map((li) => [...li.querySelectorAll(":scope > span")].map((part) => part.innerText.replace(/\s+/g, " ").trim()).join(" ")));
};
/**
 * Waits until the "In progress" list is exactly `want`. `look`: the wallet looks at Bitcoin again meanwhile (a
 * deposit's confirmations are Bitcoin's, which the wallet reads). Without it NOTHING IS PRESSED: the list must follow
 * the chain by itself.
 */
const progressIs = async (what, want, look = true) => {
    const end = Date.now() + T;
    let have;
    if (!look) await app().getByTestId("tab-bridge").click();
    for (;;) {
        if (look) await refresh();
        await page.waitForTimeout(look ? 1500 : 500);
        have = await inProgress().catch(() => undefined);
        if (JSON.stringify(have) === JSON.stringify(want)) return;
        if (Date.now() > end) throw new Error(`${what}: "In progress" shows ${JSON.stringify(have)}, not ${JSON.stringify(want)}`);
    }
};

await step(a, `${alice} makes an account at the network's landing page`, async () => {
    await signUpAtWww(a, alice);
});

await step(a, "the dock does not show an app the account has not added: the store's page of it names it Bitcoin; Add app opens it in the dock", async () => {
    await page.goto(`${HOME}/@${APP}/`);
    await carryOn(a, alice, atHome, 60000);
    // FAULT CAUGHT: the app's folder has no listing (profile.json, appstore/), or the walk's set-up did not list it:
    // the store has no page of it and no Add.
    const end = Date.now() + T;
    let store;
    for (;;) {
        store = page.frames().find((f) => f.parentFrame() === page.mainFrame() && new URL(f.url() || "about:blank").host === `appstore.${root}` && new URL(f.url()).pathname === `/app/${APP}`);
        if (store && (await store.getByTestId("add-app").isVisible().catch(() => false))) break;
        if (Date.now() > end) throw new Error("the store's page of the app did not come up with Add");
        await page.waitForTimeout(250);
    }
    check(!frameOf(page, APP), "the app was framed before it was added");
    // FAULT CAUGHT: profile.json still names "Bitcoin wallet" or "Bitcoin bridge": one of the two old apps' names.
    check(await store.getByText("Bitcoin", { exact: true }).first().isVisible(), `the store's page does not name the app "Bitcoin": ${(await text(store.locator("body"))).slice(0, 200)}`);
    await shot("01-store");
    await store.getByTestId("add-app").click();
    // FAULT CAUGHT: the content policy does not name home.<network> as a frame ancestor (it said 'none' for the
    // wallet): the dock's frame stays an empty box and the first line of the page never appears.
    await shows("the app's first line", async () => String(await frameOf(page, APP)?.getByTestId("places").isVisible()), "true", 90000);
    check(new URL(page.url()).host === `home.${root}`, `the tab is at ${page.url()}`);
    return `framed by home at ${new URL(app().url()).origin}`;
});

await step(a, "one app, as drawn: Wallet, Bridge, Settings and the Bitcoin network on the first line; no bar of its own under the dock's; the WALLET part and the BRIDGE part on one screen", async () => {
    const f = app();
    // FAULT CAUGHT: the first line lost a place (the Bridge place not added to the layout), or the page still draws
    // the wallet's own bar in the dock.
    await shows("the three places", () => f.locator('[data-testid="places"] nav a').evaluateAll((links) => links.map((l) => l.textContent.trim()).join(" | ")), "Wallet | Bridge | Settings");
    check((await f.locator("header").count()) === 0, "the page draws a bar of its own in the dock");
    await shows("the network on the first line", () => text(f.getByTestId("network")), "Testnet4");
    // FAULT CAUGHT: the two parts are not on one page (the Bridge part behind a route of its own), or a heading's
    // words are not the mock's.
    await shows("the Wallet part's heading", () => text(f.locator("#wallet-heading")), "WALLET your own bitcoin, keys in your vault");
    await shows("the Bridge part's heading", () => text(f.locator("#bridge-heading")), "BRIDGE bitcoin held 2-of-3, a token on this network");
    for (const [name, testid] of [["Send", "send"], ["Receive", "receive"]]) check((await text(f.getByTestId(testid))) === name, `the ${name} button says "${await text(f.getByTestId(testid))}"`);
    await shows("the Activity heading", () => text(f.locator("#activity-heading")), "ACTIVITY");
    // FAULT CAUGHT: the vault does not answer this app under the dock (the page then shows "Set up your wallet" or
    // "Unlock your vault" in place of the two parts): no balance is ever shown.
    await shows("the wallet's balance on Testnet4", () => text(f.getByTestId("balance")), "0 tBTC", 90000);
    check(prompts() === 0, `opening the app asked for the passkey ${prompts()} times`);
});

await step(a, "the Bridge part reads the chain through the app's client plugin: nothing held yet, the relay's newest Bitcoin block; the bridge's bitcoin is on Regtest, so on Testnet4 nothing can be moved, and one press switches the wallet", async () => {
    const f = app();
    // FAULT CAUGHT: the client plugin is not loaded or not answered in the dock, or the query service has no
    // /graphql door: the part says "Reading the bridge…" or "could not be read" and never a figure.
    await shows("what the bridge holds", held, "0 BTC");
    check((await text(f.locator("#bridge"))).includes("On this network 0 BTC held for you"), `the Bridge part says: ${(await text(f.locator("#bridge"))).slice(0, 200)}`);
    // FAULT CAUGHT: the relay's height is not the chain's (read from the wrong row), or the block's time is read
    // with the wrong byte order (a date in 1970 or the far future, not a time ago).
    const height = side("height").height;
    await shows("the relay line", relay, (have) => new RegExp(`^Relay: Bitcoin block ${height}, (\\d+ (minutes?|hours?) ago|last hour|\\d+ hours? ago|just now)$`).test(have));
    // FAULT CAUGHT: the bridge acts whatever network the wallet looks at: Move bitcoin in would then hand a
    // Regtest deposit address to a Testnet4 wallet.
    await shows("why nothing can be moved", () => text(f.getByTestId("bridge-other-network")), (have) => have.includes("holds its bitcoin on Regtest") && have.includes("looking at Testnet4"));
    check((await f.getByTestId("move-in").count()) === 0 && (await f.getByTestId("move-out").count()) === 0, "the two Move buttons are offered on another Bitcoin network");
    await shot("02-two-parts-testnet4");
    await f.getByRole("button", { name: "Switch the wallet to Regtest" }).click();
    // FAULT CAUGHT: Regtest is not among the wallet's networks where the bridge is on it.
    await shows("the network on the first line", () => text(f.getByTestId("network")), "Regtest");
    await shows("Move bitcoin in", () => text(f.getByTestId("move-in")), "Move bitcoin in");
    await shows("Move bitcoin out", () => text(f.getByTestId("move-out")), "Move bitcoin out");
    await shows("nothing on its way", () => text(f.getByTestId("nothing-in-progress")), "Nothing is on its way.");
    return await relay();
});

let coin;
let own;
await step(a, "Receive: a Regtest address from the vault's public key; a payment to it is the wallet's balance and its first line of activity", async () => {
    const f = app();
    await f.getByTestId("tab-wallet").click();
    await f.getByTestId("receive").click();
    await f.getByTestId("receive-address").waitFor({ timeout: T });
    own = (await f.getByTestId("receive-address").innerText()).replace(/\s+/g, "");
    // FAULT CAUGHT: Regtest's address form is not its own (a tb1 address: Testnet's parameters copied).
    check(/^bcrt1q[0-9a-z]{38}$/.test(own), `the address is ${own}`);
    coin = fund(own, 1500000);
    await f.getByRole("link", { name: "Wallet" }).first().click();
    // FAULT CAUGHT: the wallet does not read its Regtest server (the content policy does not allow it, or BDK is
    // opened on another network): the balance stays 0.
    await shows("the balance", async () => {
        await f.getByTestId("refresh").click().catch(() => {});
        await page.waitForTimeout(1000);
        return text(f.getByTestId("balance"));
    }, "0.015 rBTC", 90000);
    await shows("the first line of activity", () => text(f.locator("#wallet ul li").first()), (have) => have.includes("Received") && have.includes("+0.015") && have.includes("2 confirmations"));
    await shot("03-wallet-funded");
    return own;
});

/** Satoshis as the page writes a BTC figure. */
const btcText = (sats) => {
    const frac = (sats % 100000000n).toString().padStart(8, "0").replace(/0+$/, "");
    return `${sats / 100000000n}${frac ? `.${frac}` : ""}`;
};
let deposit;
let depositAddress;
/** What the bridge holds for the account once the deposit is credited: the amount less the bridge's fee, as the page said it. */
let credited;
await step(a, "Move bitcoin in is a payment of the wallet's to the account's own deposit address: the address is asked of the bridge (one transaction, no question), the Send screen is filled in, the vault signs with no prompt, and the broadcast transaction pays that address", async () => {
    const f = app();
    await f.getByTestId("tab-bridge").click();
    await f.getByTestId("move-in").click();
    await f.getByTestId("move-in-amount").fill("0.01");
    // The bridge's fee, as this screen says it (the chain's current terms): what is held afterwards is held to it.
    const feeRow = await text(f.locator("div", { hasText: /^Bridge fee/ }).last());
    const percent = /^Bridge fee (\d+(?:\.\d+)?)% of the amount$/.exec(feeRow);
    check(percent, `the fee is written "${feeRow}"`);
    credited = 1000000n - (1000000n * BigInt(Math.round(Number(percent[1]) * 100))) / 10000n;
    const before = prompts();
    await f.getByTestId("move-in-continue").click();
    // FAULT CAUGHT: the plugin's deposit_address sends no transaction, or the host refuses to sign the app's own
    // action for its own page: the screen stays on "Getting your deposit address…" or shows "Could not continue".
    await f.getByTestId("to-bridge").waitFor({ timeout: 90000 });
    depositAddress = (await f.locator("#send-to").inputValue()).trim();
    // FAULT CAUGHT: the Send screen ignores what Move bitcoin in handed it (an empty form), or the address is not
    // a 2-of-3 script address of the bridge's network (bcrt1q and 58 more: a witness script hash).
    check(/^bcrt1q[0-9a-z]{58}$/.test(depositAddress), `the Send screen pays "${depositAddress}"`);
    await shows("the amount filled in", () => f.getByLabel("Amount", { exact: true }).inputValue(), "0.01");
    await shows("the screen's title", () => text(f.locator("h1")), "Move bitcoin in");
    check((await text(f.getByTestId("to-bridge"))).includes("After 2 confirmations on Bitcoin the bridge holds the same amount for you"), `the note says: ${await text(f.getByTestId("to-bridge"))}`);
    await shot("04-move-in-send");
    await f.getByRole("button", { name: "Review" }).click();
    await f.getByTestId("review-outputs").waitFor({ timeout: T });
    await f.getByTestId("confirm-send").click();
    await f.getByTestId("sent").waitFor({ timeout: T });
    check(posted.length === 1, `${posted.length} transactions were broadcast`);
    check(prompts() === before, `moving bitcoin in asked for the passkey ${prompts() - before} times`);
    const tx = btc.Transaction.fromRaw(hex.decode(posted[0]), { allowUnknownOutputs: true });
    const outs = Array.from({ length: tx.outputsLength }, (_, i) => ({ to: tx.getOutputAddress(i, REGTEST), sats: tx.getOutput(i).amount }));
    const vout = outs.findIndex((o) => o.to === depositAddress);
    // FAULT CAUGHT: the payment goes somewhere else, or for another amount, than the page said.
    check(vout >= 0 && outs[vout].sats === 1000000n, `the broadcast transaction pays ${outs.map((o) => `${o.to}=${o.sats}`).join(", ")}`);
    // FAULT CAUGHT: the vault signed with another key, or something other than this transaction: the signature
    // does not verify for the coin it spends (BIP143, from the transaction as broadcast and the coin's own value).
    const input = tx.getInput(0);
    check(tx.inputsLength === 1 && hex.encode(input.txid) === coin.txid, "it does not spend the wallet's coin");
    const [signature, publicKey] = input.finalScriptWitness;
    check(btc.p2wpkh(publicKey, REGTEST).address === own, "the witness's key is not the address's");
    const digest = tx.preimageWitnessV0(0, btc.p2pkh(publicKey, REGTEST).script, btc.SigHash.ALL, BigInt(coin.value));
    check(secp256k1.verify(secp256k1.Signature.fromDER(signature.slice(0, -1)), digest, publicKey, { lowS: true }), "the vault's signature does not verify");
    deposit = { txid: txidOf(tx), vout, raw: hex.encode(tx.unsignedTx) };
    return `to ${depositAddress.slice(0, 20)}…, txid ${deposit.txid.slice(0, 16)}…`;
});

await step(a, 'In progress follows the deposit: "0 of 2 confirmations" in the mempool, "1 of 2" in a block, then "2 of 2" waiting for its proof; the relay line follows each block', async () => {
    // FAULT CAUGHT: the wallet's payments to the deposit address are not found in its history (the Bridge part
    // would say "Nothing is on its way" while bitcoin is on its way), or the count is not Bitcoin's.
    await progressIs("in the mempool", ["Deposit 0.01 0 of 2 confirmations"]);
    const first = side("mine", deposit.raw);
    confirm(deposit.txid, first.height);
    deposit.block = first.id;
    await progressIs("in a block", ["Deposit 0.01 1 of 2 confirmations"]);
    // FAULT CAUGHT: the relay line is read once and never again (nothing the walk presses reads the relay: the
    // line follows the relay's own word).
    await shows("the relay line", relay, (have) => have.startsWith(`Relay: Bitcoin block ${first.height},`));
    const second = side("mine");
    await progressIs("one block on top", ["Deposit 0.01 2 of 2 confirmations, waiting for its proof here"]);
    await shows("the relay line", relay, (have) => have.startsWith(`Relay: Bitcoin block ${second.height},`));
    check((await held()) === "0 BTC", `before the proof the bridge holds ${await held()}`);
    await shot("05-deposit-in-progress");
});

await step(a, "once anyone proves the payment, the bridge holds it for this account, less its fee, and it is no longer in progress", async () => {
    side("deposit", deposit.raw, deposit.block, String(deposit.vout));
    // FAULT CAUGHT: the deposit address was not this account's (the credit goes to another account and this one
    // still holds 0), or what is held is read for the wrong account, or the bridge is asked about the output with
    // its id's bytes in the wrong order (the row stays "in progress" for ever).
    // (Nothing pressed: the bridge's word that it credited the output takes the row away.)
    await progressIs("credited", [], false);
    await shows("what the bridge holds", held, `${btcText(credited)} BTC`);
    await shot("06-held");
    return `${btcText(credited)} BTC held`;
});

await step(a, "a withdrawal that is in no batch yet can be taken back: Cancel is on its line, and what was set aside is held for the account again", async () => {
    const f = app();
    await f.getByTestId("move-out").click();
    await f.getByTestId("move-out-amount").fill("0.002");
    await f.getByTestId("move-out-ask").click();
    await f.getByTestId("move-out-done").waitFor({ timeout: 90000 });
    await progressIs("asked for", ["Withdraw 0.002 waiting for the next batch"], false);
    await shows("what the bridge still holds", held, `${btcText(credited - 210100n)} BTC`);
    // FAULT CAUGHT: Cancel sends another request's number, or what the chain said of it does not reach the page: the line
    // stays, or what is held stays short.
    await app().getByTestId("cancel-withdrawal").click();
    await shows("what the bridge holds again", held, `${btcText(credited)} BTC`, 90000);
    await progressIs("cancelled", [], false);
});

let payout;
await step(a, "Move bitcoin out pays the wallet's own next address unless another is written; what is set aside is the amount, the fee limit and the service fee; one transaction, and it is in progress", async () => {
    const f = app();
    await f.getByTestId("move-out").click();
    await shows("what is held, on the screen", () => text(f.getByTestId("move-out-held")), `Held for you: ${btcText(credited)} BTC`);
    const to = (await f.getByTestId("move-out-to").inputValue()).trim();
    // FAULT CAUGHT: the address is not the wallet's own (empty, or the deposit address): bitcoin would be paid
    // where the wallet does not find it. That it IS the wallet's is shown two steps on, when the payment arrives.
    check(/^bcrt1q[0-9a-z]{38}$/.test(to) && to !== own, `Pay to is "${to}" (the address already used is ${own})`);
    check((await text(f.getByTestId("move-out-to-says"))) === "Your own wallet: its next unused address.", `under it: ${await text(f.getByTestId("move-out-to-says"))}`);
    await f.getByTestId("move-out-amount").fill("0.005");
    // FAULT CAUGHT: the sum leaves the service fee or the fee limit out: the person is told less than is locked.
    await shows("what is set aside", () => text(f.locator("section", { hasText: "What is set aside" }).locator("div.font-semibold")), "Set aside until it is paid 0.005101");
    await shot("07-move-out");
    await f.getByTestId("move-out-ask").click();
    // FAULT CAUGHT: the plugin packs another action or other figures than the service's withdraw takes: the chain
    // refuses and the screen says "The bridge did not take it".
    await shows("what was done", () => text(f.getByTestId("move-out-done")), (have) => have.startsWith(`Asked the bridge to pay 0.005 bitcoin to ${to}, with at most 0.0001 in network fees.`), 90000);
    payout = { to };
    await progressIs("asked for", ["Withdraw 0.005 waiting for the next batch"], false);
    // Less 500,000 + 10,000 + 100.
    await shows("what the bridge still holds", held, `${btcText(credited - 510100n)} BTC`);
});

await step(a, 'the withdrawal in progress names its batch and its signatures: "batch 1, signed 0 of 3", then "2 of 3" when two providers have signed', async () => {
    const { batch } = side("batch");
    // FAULT CAUGHT: the batch or the count of signatures is not read from the chain (a fixed text, or the count of
    // signing REQUESTS, which is 2 as soon as they are asked for).
    await progressIs("in a batch", [`Withdraw 0.005 batch ${batch}, signed 0 of 3`], false);
    // FAULT CAUGHT: Cancel is still offered for a withdrawal the bridge has committed to (the chain would refuse it).
    check((await app().getByTestId("cancel-withdrawal").count()) === 0, "Cancel is offered for a withdrawal that is in a batch");
    const gathered = side("gather");
    payout.raw = gathered.raw;
    // (What the payout spends that this run never saw: the bridge's, by its plan.)
    for (const input of gathered.inputs) if (!coinAt(input.txid, input.vout)) before.set(`${input.txid}:${input.vout}`, { ...someone, value: input.value });
    await progressIs("signed", [`Withdraw 0.005 batch ${batch}, signed 2 of 3`], false);
    await shot("08-withdraw-signed");
});

await step(a, "when the signed transaction is confirmed and proven, nothing is in progress, the unused fee is back, and the bitcoin is in the wallet: one more line of activity", async () => {
    const tx = btc.Transaction.fromRaw(hex.decode(payout.raw), PARSE);
    const paid = Array.from({ length: tx.outputsLength }, (_, i) => ({ to: addressOf(hex.encode(tx.getOutput(i).script)), sats: tx.getOutput(i).amount }));
    check(paid[0].to === payout.to && paid[0].sats === 500000n, `the bridge's transaction pays ${paid.map((o) => `${o.to}=${o.sats}`).join(", ")}`);
    const first = side("mine", payout.raw);
    // The wallet's server learns of it as Bitcoin does: in that block.
    txs.push(esploraTx(tx, confirmedAt(first.height), coinAt));
    side("mine");
    side("complete", payout.raw, first.id);
    await progressIs("settled", [], false);
    // FAULT CAUGHT: what is held does not follow the bridge settling (it would still say what it said).
    const now = await shows("what the bridge holds", held, (have) => {
        const m = /^0\.(\d+) BTC$/.exec(have);
        const sats = m ? Number(m[1].padEnd(8, "0")) : 0;
        // More than before (the unused part of the fee limit came back), and less than if no fee had been paid.
        return BigInt(sats) > credited - 510100n && BigInt(sats) < credited - 500100n;
    });
    const f = app();
    await f.getByTestId("tab-wallet").click();
    // FAULT CAUGHT: Move bitcoin out's address was not one of this wallet's: the payment never shows here.
    await shows("the newest line of activity", () => text(f.locator("#wallet ul li").first()), (have) => have.includes("Received") && have.includes("+0.005"), 90000);
    await shot("09-settled");
    return `the bridge holds ${now}; the wallet received 0.005`;
});

await step(a, "Settings holds what the wallet's held: the networks (Regtest among them here), the kind of address, the wallets, the recovery phrase and the vault; nobody was asked for a passkey and the tab never left the dock", async () => {
    const f = app();
    await f.getByTestId("tab-settings").click();
    await shows("the screen's title", () => text(f.locator("h1")), "Settings");
    // FAULT CAUGHT: the Settings place lost a section in the merge, or Regtest cannot be chosen there.
    const networks = await f.locator('[role="radiogroup"][aria-label="Network"] label').evaluateAll((labels) => labels.map((l) => l.innerText.trim().split(/\s/)[0]));
    check(JSON.stringify(networks) === JSON.stringify(["Bitcoin", "Testnet4", "Signet", "Regtest"]), `the networks are ${networks}`);
    await f.getByRole("button", { name: /Show recovery phrase/ }).waitFor({ timeout: T });
    await f.getByTestId("import-wallet").waitFor({ timeout: T });
    await shot("10-settings");
    check(prompts() === 0, "a passkey was asked for");
    check(new URL(page.url()).host === `home.${root}`, `the tab is at ${page.url()}`);
    check(new URL(app().url()).origin === originOf(APP), `the app's frame is at ${app().url()}`);
});

await step(a, "the wallet's keys and signatures came through the app's own client plugin: no page of the app framed the older supervisor, from the first screen to the last", async () => {
    // FAULT CAUGHT: the wallet reaches the vault through `getSupervisor()` (host:vault in the older supervisor's
    // frame): it then works only where a browser lists a frame's ancestors, and not in the dock in Firefox.
    check(older.length === 0, `the app's page framed the older supervisor: ${[...new Set(older)].join(", ")} (${older.length} times)`);
});

await step(a, "the wallet's addresses did not move: the older way to the vault (host:vault, asked here by this script from the app's page, for the same person) gives the key of the address Receive showed", async () => {
    // FAULT CAUGHT: the keys the client plugin answers are not the keys the wallet had (another seed, another
    // derivation, another app's): a person's bitcoin is at addresses the wallet no longer watches or signs for.
    // (This step frames the older supervisor itself: it is the last, after the check above.)
    const H = 0x80000000;
    const xpub = await app().evaluate(async (path) => {
        const lib = await import("/common/common-lib.js");
        return lib.getSupervisor().functionCall({ service: "host", plugin: "vault", intf: "keys", method: "extendedPublic", params: [{ seed: "bitcoin", suite: "bip39-bip32-k1-v1", path, tweak: undefined, expected: undefined }] });
    }, [(H | 84) >>> 0, (H | 1) >>> 0, H >>> 0]);
    check(typeof xpub === "string" && xpub.startsWith("xpub"), `the older way answered ${JSON.stringify(xpub)}`);
    const receiving = HDKey.fromExtendedKey(xpub).deriveChild(0);
    const first = Array.from({ length: 3 }, (_, i) => btc.p2wpkh(receiving.deriveChild(i).publicKey, REGTEST).address);
    check(first[0] === own, `Receive showed ${own}; the key the wallet had before gives ${first.join(", ")}`);
    return `m/84'/1'/0'/0/0 of the app's seed "bitcoin" is ${own} by both ways`;
});

check(elsewhere.size === 0, `the wallet asked servers this script does not play: ${[...elsewhere]}`);
check(unplayed.size === 0, `the wallet asked a server for what this script does not answer: ${[...unplayed]}`);
await done();
