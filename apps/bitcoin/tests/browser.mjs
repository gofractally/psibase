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
//   - NOBODY makes the batch, asks the signers, gathers their signatures,
//     brings a header or a proof for the person, or sends the signed
//     payment to Bitcoin: the page has the batch made, the bridge asks its
//     signers and takes each signature as a provider's daemon publishes it
//     and tells the bridge, and the page does the rest itself. side.sh
//     only runs two of the providers' real daemons (the third is away), as
//     their operators would keep them.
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
/** The simulated Bitcoin chain as bitcoin.py keeps it: its blocks (each one's header and id), by height; and their ids. */
const blocks = () => JSON.parse(fs.readFileSync(process.env.BITCOIN_STATE, "utf8"));
const chain = () => blocks().map((b) => b.id);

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
 * (side.sh sign); a real Esplora knows every coin, and says no transaction's fee without them.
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
/** What the wallet broadcast, as hex; and each by its id. */
const posted = [];
const raws = new Map();
/** The hash beside a transaction in its block, as bitcoin.py makes a block of two: what a proof of it names. */
const OTHER = "ab".repeat(32);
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
        raws.set(net.txs[net.txs.length - 1].txid, raw);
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
    // WHAT A PROOF IS MADE OF, which the page reads to bring its own: a block's header (the one bitcoin.py
    // mined: the relay checks its proof of work), a transaction whole, and its place in its block.
    if ((m = /^\/block\/([0-9a-f]{64})\/header$/.exec(p)) && net.headers) {
        const block = net.headers().find((b) => b.id === m[1]);
        if (block) return text(block.raw);
    }
    // (A transaction the server does not have is an answer too: the page asks before it sends a signed payment out.)
    if ((m = /^\/tx\/([0-9a-f]{64})\/hex$/.exec(p))) return raws.has(m[1]) ? text(raws.get(m[1])) : route.fulfill({ status: 404, headers: cors, body: "Transaction not found" });
    if ((m = /^\/tx\/([0-9a-f]{64})\/merkle-proof$/.exec(p))) {
        const t = net.txs.find((x) => x.txid === m[1]);
        if (t?.status.confirmed) return json({ block_height: t.status.block_height, merkle: [OTHER], pos: 1 });
        return route.fulfill({ status: 404, headers: cors, body: "Transaction not found or is unconfirmed" });
    }
    unplayed.add(`${net.name} ${route.request().method()} ${p.replace(/[0-9a-f]{64}/g, "<hash>")}`);
    return route.fulfill({ status: 404, headers: cors, body: "not found" });
};
const regtest = esplora({ name: "regtest", tip, hash: blockHash, time: blockTime, txs, takes: true, headers: blocks });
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
 * The WALLET looks at Bitcoin again: the Bridge screen's button for it. NOTHING OF THE BRIDGE IS ASKED BY IT. What the Bridge
 * screen shows of the chain (what is held, a withdrawal's progress, whether a deposit is credited, the relay's newest
 * block) is the answer of the app's live queries, which follows the chain by itself: the checks of those press nothing.
 */
const refresh = async () => {
    await app().getByTestId("tab-bridge").click();
    await app().getByTestId("bridge-refresh").click();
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

await step(a, "one app, as drawn: Wallet, Bridge, Relay, Settings and the Bitcoin network on the first line; no bar of its own under the dock's; the Wallet screen shows a person's own bitcoin and nothing of the bridge's", async () => {
    const f = app();
    // FAULT CAUGHT: the first line lost a place (the Bridge place not added to the layout), or the page still draws
    // the wallet's own bar in the dock.
    await shows("the four places", () => f.locator('[data-testid="places"] nav a').evaluateAll((links) => links.map((l) => l.textContent.trim()).join(" | ")), "Wallet | Bridge | Relay | Settings");
    check((await f.locator("header").count()) === 0, "the page draws a bar of its own in the dock");
    await shows("the network on the first line", () => text(f.getByTestId("network")), "Testnet4");
    // FAULT CAUGHT: the two holdings on one screen again, as two figures under each other that read as one
    // wallet's: what the bridge holds is a token held by others, and has a screen of its own.
    await shows("the Wallet screen's heading", () => text(f.locator("#wallet-heading")), "WALLET bitcoin on Testnet4, spent only by your keys");
    check((await f.locator("#bridge").count()) === 0, "the Bridge part is on the Wallet screen");
    for (const [name, testid] of [["Send", "send"], ["Receive", "receive"]]) check((await text(f.getByTestId(testid))) === name, `the ${name} button says "${await text(f.getByTestId(testid))}"`);
    await shows("the Activity heading", () => text(f.locator("#activity-heading")), "ACTIVITY");
    // FAULT CAUGHT: the vault does not answer this app under the dock (the page then shows "Set up your wallet" or
    // "Unlock your vault" in place of the two parts): no balance is ever shown.
    await shows("the wallet's balance on Testnet4", () => text(f.getByTestId("balance")), "0 tBTC", 90000);
    check(prompts() === 0, `opening the app asked for the passkey ${prompts()} times`);
});

await step(a, "the Bridge screen reads the chain through the app's client plugin: nothing held yet, written as a token and never as the wallet's bitcoin; the relay's newest Bitcoin block; the bridge's bitcoin is on Regtest, so on Testnet4 nothing can be moved, and one press switches the wallet", async () => {
    const f = app();
    await f.getByTestId("tab-bridge").click();
    await shows("the Bridge screen's heading", () => text(f.locator("#bridge-heading")), "BRIDGE a token on this network, backed by bitcoin three signers hold");
    check((await f.locator("#wallet").count()) === 0, "the Wallet part is on the Bridge screen");
    // FAULT CAUGHT: the client plugin is not loaded or not answered in the dock, or the query service has no
    // /graphql door: the part says "Reading the bridge…" or "could not be read" and never a figure.
    await shows("what the bridge holds", held, "0 btc");
    // FAULT CAUGHT: the bridge's figure written like the wallet's (the same unit, nothing saying it is a token, or
    // nothing saying which Bitcoin network's coins back it).
    check((await text(f.locator("#bridge"))).includes("0 btc token held for you"), `the Bridge screen says: ${(await text(f.locator("#bridge"))).slice(0, 200)}`);
    await shows("what backs it", () => text(f.getByTestId("bridge-backing")), "Backed by bitcoin on Regtest, paid out by 2 of 3 signers.");
    // FAULT CAUGHT: the relay's height is not the chain's (read from the wrong row), or the block's time is read
    // with the wrong byte order (a date in 1970 or the far future, not a time ago).
    const height = side("height").height;
    await shows("the relay line", relay, (have) => new RegExp(`^Relay: Bitcoin block ${height}, (\\d+ (minutes?|hours?) ago|last hour|\\d+ hours? ago|just now)$`).test(have));
    // FAULT CAUGHT: the bridge acts whatever network the wallet looks at: Move bitcoin in would then hand a
    // Regtest deposit address to a Testnet4 wallet.
    await shows("why nothing can be moved", () => text(f.getByTestId("bridge-other-network")), (have) => have.includes("holds its bitcoin on Regtest") && have.includes("looking at Testnet4"));
    check((await f.getByTestId("move-in").count()) === 0 && (await f.getByTestId("move-out").count()) === 0, "the two Move buttons are offered on another Bitcoin network");
    await shot("02-bridge-testnet4");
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

let relayBefore;
await step(a, 'In progress follows the deposit: "0 of 2 confirmations" in the mempool, "1 of 2" in a block that NOBODY brings to the relay: the relay line stands still and nothing is held', async () => {
    // FAULT CAUGHT: the wallet's payments to the deposit address are not found in its history (the Bridge part
    // would say "Nothing is on its way" while bitcoin is on its way), or the count is not Bitcoin's.
    await progressIs("in the mempool", ["Deposit 0.01 0 of 2 confirmations"]);
    relayBefore = side("height").height;
    // (No relayer in this walk from here to the credit: `quiet` mines a block and tells the relay nothing.)
    const first = side("quiet", deposit.raw);
    confirm(deposit.txid, first.height);
    deposit.block = first.id;
    await progressIs("in a block", ["Deposit 0.01 1 of 2 confirmations"]);
    await shows("the relay line", relay, (have) => have.startsWith(`Relay: Bitcoin block ${relayBefore},`));
    check((await held()) === "0 btc", `before the proof the bridge holds ${await held()}`);
    await shot("05-deposit-in-progress");
});

await step(a, 'NOTHING IS SENT WITH NOBODY PRESSING: when Bitcoin has made the payment deep enough, the line says its proof waits for the person and what it costs them, the relay stands still and nothing is held. EACH PERSON BRINGS THEIR OWN PROOF: at "Prove it now" the page brings the two block headers the relay lacks and the proof, in one transaction signed as the account; nobody else does anything, and the bridge holds the deposit', async () => {
    const second = side("quiet");
    // FAULT CAUGHT: the page's part on for a person who never switched it on (this account was made in this walk and
    // chose nothing): a transaction signed as them, on their fuel, that nobody pressed for. The line would say
    // "bringing…" and go, and never say that it waits for the person; the relay would move and the deposit be held.
    // (The wallet looks at Bitcoin again, which is how it learns the payment is two deep; nothing else is pressed.)
    await progressIs("deep enough, and waiting for the person", ["Deposit 0.01 2 of 2 confirmations, waiting for you to prove it (uses your fuel)"]);
    await shows("the relay line, with nothing sent", relay, (have) => have.startsWith(`Relay: Bitcoin block ${relayBefore},`));
    check((await held()) === "0 btc", `before the press the bridge holds ${await held()}`);
    await shows("the line's button", () => text(app().getByTestId("prove-deposit")), "Prove it now");
    // FAULT CAUGHT: the press looks and sends nothing; the headers and the proof go in two transactions and the
    // second is never sent; the proof names the block's hash or a sibling with its bytes in the wrong order (the
    // chain refuses it and the row says its proof failed); the deposit address was not this account's (the credit
    // goes elsewhere and this one still holds 0). Nobody in this walk brings a header or a proof but this press.
    await app().getByTestId("prove-deposit").click();
    await progressIs("credited by the person's own proof", []);
    // FAULT CAUGHT: the relay learned nothing from the proof's transaction (the headers were not in it).
    await shows("the relay line", relay, (have) => have.startsWith(`Relay: Bitcoin block ${second.height},`));
    check(second.height === relayBefore + 2, `the relay was at ${relayBefore} and Bitcoin is at ${second.height}`);
    // What is held: the amount less the bridge's fee as the screen said it, and not less (who proves is paid the
    // proof's share of that fee, and here that is the depositor).
    const now = await shows("what the bridge holds", held, (have) => /^0\.\d+ btc$/.test(have) && have !== "0 btc");
    const sats = BigInt(now.slice(2, -4).padEnd(8, "0"));
    check(sats >= credited && sats <= 1000000n, `the bridge holds ${now} for a deposit of 0.01 whose fee leaves ${btcText(credited)}`);
    credited = sats;
    check(prompts() === 0, `proving asked for the passkey ${prompts()} times`);
    await shot("06-held");
    return `nothing sent until the press; then ${now} held, and the relay went from block ${relayBefore} to ${second.height} by the page's own transaction`;
});

await step(a, 'a withdrawal that is in no batch yet can be taken back: Cancel is on its line, and what was set aside is held for the account again. NOTHING HAS ITS BATCH STARTED WITH NOBODY PRESSING: once the time the bridge named has come (here a batch takes one request, so at once: the plugin has Home wake it three seconds after) the line says that it waits for the person to start it and what that costs them, and offers "Start it now"', async () => {
    const f = app();
    await f.getByTestId("move-out").click();
    await f.getByTestId("move-out-amount").fill("0.002");
    await f.getByTestId("move-out-ask").click();
    await f.getByTestId("move-out-done").waitFor({ timeout: 90000 });
    // FAULT CAUGHT: the time the bridge names for the batch does not reach the plugin, or its wake never comes (the
    // line never says the batch waits for the person); a batch started for a person who allowed nothing (the line
    // would name a batch).
    await progressIs("asked for", ["Withdraw 0.002 waiting for the next batch, waiting for you to start it (uses your fuel)"], false);
    check((await text(app().getByTestId("make-batch"))) === "Start it now", `the withdrawal's line offers "${await text(app().getByTestId("make-batch"))}"`);
    await shows("what the bridge still holds", held, `${btcText(credited - 210100n)} btc`);
    // FAULT CAUGHT: Cancel sends another request's number, or what the chain said of it does not reach the page: the line
    // stays, or what is held stays short.
    await app().getByTestId("cancel-withdrawal").click();
    await shows("what the bridge holds again", held, `${btcText(credited)} btc`, 90000);
    await progressIs("cancelled", [], false);
});

let payout;
await step(a, "Move bitcoin out pays the wallet's own next address unless another is written; what is set aside is the amount, the fee limit and the service fee; one transaction, and it is in progress", async () => {
    const f = app();
    await f.getByTestId("move-out").click();
    await shows("what is held, on the screen", () => text(f.getByTestId("move-out-held")), `Held for you: ${btcText(credited)} btc`);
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
    await progressIs("asked for", ["Withdraw 0.005 waiting for the next batch, waiting for you to start it (uses your fuel)"], false);
    // Less 500,000 + 10,000 + 100.
    await shows("what the bridge still holds", held, `${btcText(credited - 510100n)} btc`);
});

await step(a, 'NOBODY ELSE STARTS A PAYMENT OUT: at "Start it now" the page has the batch made, in one transaction as her (the bridge fixes the payment and asks its three signers in it); the line names its batch and its signatures, "batch 1, signed 0 of 3". When two providers\' daemons have signed, the bridge has their signatures with nobody gathering them, the line says the payment waits for the person and NOTHING IS SENT TO BITCOIN; at "Send it now" THE PAGE SENDS THE PAYMENT TO BITCOIN', async () => {
    // FAULT CAUGHT: nobody makes the batch (the withdrawal waits for ever: no step of this walk sends makeBatch or
    // requestSigs, and nothing here is pressed but this); the batch or the count of signatures is not read from the
    // chain (a fixed text, or the count of signing REQUESTS, which is 3 as soon as the batch is made).
    await shows("the line's button", () => text(app().getByTestId("make-batch")), "Start it now");
    await app().getByTestId("make-batch").click();
    const line = await shows("the withdrawal, in the batch her press started", async () => (await inProgress())[0] ?? "", (have) => /^Withdraw 0\.005 batch \d+, signed 0 of 3$/.test(have), 90000);
    const batch = Number(/batch (\d+)/.exec(line)[1]);
    await progressIs("in a batch", [`Withdraw 0.005 batch ${batch}, signed 0 of 3`], false);
    // FAULT CAUGHT: Cancel is still offered for a withdrawal the bridge has committed to (the chain would refuse it).
    check((await app().getByTestId("cancel-withdrawal").count()) === 0, "Cancel is offered for a withdrawal that is in a batch");
    const sentBefore = posted.length;
    // (The providers' daemons, one pass each until two signers' signatures are the bridge's. No gather is sent:
    // a daemon tells the bridge of each signature in the transaction that publishes it.)
    const gathered = side("sign", String(batch));
    payout.raw = gathered.raw;
    payout.batch = batch;
    payout.txid = txidOf(btc.Transaction.fromRaw(hex.decode(gathered.raw), PARSE));
    // (What the payout spends that this run never saw: the bridge's, by its plan.)
    for (const input of gathered.inputs) if (!coinAt(input.txid, input.vout)) before.set(`${input.txid}:${input.vout}`, { ...someone, value: input.value });
    // FAULT CAUGHT: the page sends for a person who never switched that on (the line would go straight to "Sent to
    // Bitcoin" and the server would have the payment); the bridge's word that two have signed does not reach the
    // page (the line would stay at "signed 0 of 3"). NOTHING IS PRESSED up to here.
    await progressIs("signed, and waiting for the person", [`Withdraw 0.005 batch ${batch}, signed 2 of 3, waiting for you to send it to Bitcoin`], false);
    check(posted.length === sentBefore, `${posted.length - sentBefore} transactions were sent to Bitcoin with nobody pressing`);
    await shows("the line's button", () => text(app().getByTestId("settle-payout")), "Send it now");
    // FAULT CAUGHT: a signed payment sits on this network until somebody else sends it to Bitcoin (nobody in this
    // walk does); the page sends something other than the transaction the signers signed; it is sent again at
    // every look.
    await app().getByTestId("settle-payout").click();
    await progressIs("sent to Bitcoin at the press", [`Withdraw 0.005 batch ${batch}, signed 2 of 3, Sent to Bitcoin, waiting for a block`], false);
    const sent = posted.slice(sentBefore);
    check(sent.length === 1 && sent[0] === payout.raw, `the page sent ${sent.length} transactions to Bitcoin${sent.length ? `, the first ${sent[0] === payout.raw ? "being" : "NOT being"} the batch's` : ""}`);
    check(txs.some((t) => t.txid === payout.txid), `the server does not have ${payout.txid}`);
    await shot("08-withdraw-signed");
});

await step(a, 'OUT AS IN: Bitcoin confirms the payment in blocks NOBODY brings to the relay, and the line says its proof waits for the person and what it costs them; nothing is sent. THE SWITCH: "Send my proofs without asking" is off and says so; switched on, the page brings the headers and the payment\'s proof in one transaction with nothing else pressed; nothing is in progress, the unused fee is back, and the bitcoin is in the wallet', async () => {
    const tx = btc.Transaction.fromRaw(hex.decode(payout.raw), PARSE);
    const paid = Array.from({ length: tx.outputsLength }, (_, i) => ({ to: addressOf(hex.encode(tx.getOutput(i).script)), sats: tx.getOutput(i).amount }));
    check(paid[0].to === payout.to && paid[0].sats === 500000n, `the bridge's transaction pays ${paid.map((o) => `${o.to}=${o.sats}`).join(", ")}`);
    const relayWas = side("height").height;
    // (No relayer and no publisher from here to the settlement: `quiet` mines a block and tells the relay nothing.)
    const first = side("quiet", payout.raw);
    confirm(payout.txid, first.height);
    const second = side("quiet");
    // FAULT CAUGHT: the proof sent for a person who never switched that on (the row would go, and the relay move);
    // the page not looking at Bitcoin again for a payment it sent (the row would say "Sent to Bitcoin, waiting for
    // a block" for ever, and the person would not know there is something to press).
    // (The wallet looks at Bitcoin again, which is how the page learns the payment is two deep; nothing else is pressed.)
    await progressIs("confirmed on Bitcoin, and waiting for the person", [`Withdraw 0.005 batch ${payout.batch}, signed 2 of 3, confirmed on Bitcoin, waiting for you to prove it (uses your fuel)`]);
    await shows("the relay line, with nothing sent", relay, (have) => have.startsWith(`Relay: Bitcoin block ${relayWas},`));
    await shows("the line's button", () => text(app().getByTestId("settle-payout")), "Prove it now");
    // THE SWITCH. FAULT CAUGHT: it reads on for a person who never chose, or says nothing of what it does and at
    // whose cost; switched on, the page still waits (the row would stay for ever: nobody in this walk brings a
    // header or calls `complete`, and nothing but the switch is pressed); the proof is sent without the headers it
    // stands on.
    await app().getByTestId("tab-relay").click();
    const part = app().getByTestId("own-proofs");
    check((await part.getAttribute("aria-checked")) === "false", `"Send my proofs without asking" is ${await part.getAttribute("aria-checked")} for a person who never chose`);
    await shows("what the switch says, off", () => text(app().getByTestId("own-proofs-says")), "Off: each waits for your press.");
    await part.click();
    await shows("what the switch says, on", () => text(app().getByTestId("own-proofs-says")), "On: sent as soon as each can be made, while this page is open, on your fuel.");
    await progressIs("settled by the page's own proof, once switched on", [], false);
    await shows("the relay line", relay, (have) => have.startsWith(`Relay: Bitcoin block ${second.height},`));
    check(second.height > relayWas, `the relay was at ${relayWas} and Bitcoin is at ${second.height}`);
    // FAULT CAUGHT: what is held does not follow the bridge settling (it would still say what it said).
    const now = await shows("what the bridge holds", held, (have) => {
        const m = /^0\.(\d+) btc$/.exec(have);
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

/** Home's question about background transactions is up and drawn whole (nothing of it still moving): only then is an answer pressed. */
const homeAsks = () =>
    shows(
        "Home's question about background transactions, drawn whole",
        () =>
            page.evaluate(
                () =>
                    document.querySelectorAll("#bg-ask").length === 1 &&
                    ["#bg-ask > header", "#bg-ask-body"].every((part) => document.querySelector(part)?.getAnimations().length === 0) &&
                    ["bg-ask-allow", "bg-ask-not-now"].every((id) => document.getElementById(id) && getComputedStyle(document.getElementById(id)).opacity === "1"),
            ),
        (have) => have === true,
    );
/** Home's notice of a transaction this app sent in the background, if it is up: Home's sentence, and the app's words in their own block. */
const homeTold = () =>
    page.evaluate((app) => {
        const line = document.querySelector(`#bg-notices .bg-notice[data-app="${app}"]`);
        return line ? { what: line.querySelector(".bg-notice-what")?.textContent ?? "", said: line.querySelector(".app-said")?.textContent ?? "" } : null;
    }, APP);

await step(a, 'SHE ALLOWS THE APP TO START HER PAYMENTS OUT. "Allow", under "Your part" on the Relay screen, has HOME ask her, in Home\'s own sheet, with the app\'s purpose set apart; she allows it and the Relay screen says it is on. A withdrawal asked after that IS STARTED BY THE APP ITSELF when its time comes, WITH NOTHING PRESSED: its line names its batch; Home says that Bitcoin submitted a transaction in the background, with the app\'s own words for it; nobody is asked for a passkey', async () => {
    const f = app();
    await f.getByTestId("tab-relay").click();
    // FAULT CAUGHT: "On" said for a person who was never asked.
    await shows("what it says before", () => text(f.getByTestId("background-says")), "Off: each waits for your press.");
    check((await homeTold()) === null, `Home already tells of a background transaction: ${JSON.stringify(await homeTold())}`);
    await f.getByTestId("allow-background").click();
    await homeAsks();
    // FAULT CAUGHT: the question put with other words than the app's purpose (a person allows what they were not told).
    const reason = await page.evaluate(() => document.querySelector("#bg-ask-reason")?.textContent ?? "");
    check(reason === "Start the Bitcoin payment of your withdrawals when it is due", `Home shows the app's purpose as "${reason}"`);
    await shot("09b-background-asked");
    await page.locator("#bg-ask-allow").click();
    // FAULT CAUGHT: her answer does not reach the page (it would still say Off and offer Allow).
    await shows("what it says, allowed", () => text(f.getByTestId("background-says")), (have) => have.startsWith("On: started when each is due, while this app is open (uses your fuel)."));
    check((await f.getByTestId("allow-background").count()) === 0, '"Allow" is still offered');
    await f.getByTestId("tab-bridge").click();
    const asked = prompts();
    await f.getByTestId("move-out").click();
    await f.getByTestId("move-out-amount").fill("0.003");
    await f.getByTestId("move-out-ask").click();
    await f.getByTestId("move-out-done").waitFor({ timeout: 90000 });
    // (Back to the Bridge screen, where the line is: a tab, which sends nothing.)
    await f.getByTestId("tab-bridge").click();
    // NOTHING IS PRESSED FROM HERE. FAULT CAUGHT: the plugin does not start the batch (the line would wait for her,
    // with "Start it now"); it is started as a transaction Home must ask about (a sheet would be up, and the line
    // would wait); Home is not told what was sent in her name. (The providers' daemons sign as soon as the batch is
    // made, so the line may already say that one or two of them have.)
    const line = await shows("the withdrawal, in a batch the app started itself", async () => (await inProgress())[0] ?? "", (have) => /^Withdraw 0\.003 batch \d+, signed [0-3] of 3/.test(have), 90000);
    const told = await shows("Home's notice of it", homeTold, (have) => have !== null && typeof have === "object", 30000);
    check(told.what === "Bitcoin submitted a transaction in the background", `Home's notice says "${told.what}"`);
    check(told.said === "Start the Bitcoin payment that pays your withdrawal", `the app's words in Home's notice are "${told.said}"`);
    check(prompts() === asked, `the passkey was asked for ${prompts() - asked} times`);
    await shot("09c-background-started");
    return `${line}; Home: "${told.what}", the app's words "${told.said}"`;
});

await step(a, "the Relay screen shows the Bitcoin headers this network has, newest first, each with whether a proof may name it yet; a block mined now arrives with nothing pressed; its i says what the relay is and links to the write-up", async () => {
    const f = app();
    await f.getByTestId("tab-relay").click();
    await shows("the Relay screen's heading", () => text(f.locator("#relay-heading")), "RELAY the Bitcoin block headers this network has");
    const height = side("height").height;
    // FAULT CAUGHT: the relay's blocks do not reach the page (the app's plugin does not hand the relay's answer on,
    // or the relay's plugin has no list): the screen waits for ever.
    await shows("the relay's newest block", () => text(f.getByTestId("relay-height")), String(height), 90000);
    await shows("that it is live", () => text(f.getByTestId("relay-current")), "Live");
    const rows = () => f.locator('[data-testid="relay-block"]').evaluateAll((rows) => rows.map((li) => [Number(li.dataset.height), li.dataset.provable === "true", li.innerText.replace(/\s+/g, " ").trim()]));
    const kept = /^(\d+), from block (\d+)$/.exec(await text(f.getByTestId("relay-kept")));
    check(kept !== null, `Headers kept says: ${await text(f.getByTestId("relay-kept"))}`);
    const first = Number(kept[2]);
    check(Number(kept[1]) === height - first + 1, `${kept[1]} headers kept from block ${first} at height ${height}`);
    // FAULT CAUGHT: a block marked as one a proof may name before it is deep enough (two confirmations here), the
    // list in another order than Bitcoin's, or a height whose row is missing.
    let have = await rows();
    const want = Math.min(height - first + 1, 100);
    check(have.length === want, `${have.length} rows, not ${want}`);
    check(have.every(([h], i) => h === height - i), `the heights are ${have.map(([h]) => h).slice(0, 8)}`);
    check(have[0][1] === false && have[0][2].endsWith("1 more block"), `the newest row says: ${have[0][2]}`);
    check(have.slice(1).every(([, provable, said]) => provable && said.endsWith("Proof may name it")), `the rows under it say: ${have.slice(1, 4).map((r) => r[2]).join(" / ")}`);
    await shows("what a proof may name", () => text(f.getByTestId("relay-provable")), height - 1 === first ? `Block ${first}` : `Blocks ${first} to ${height - 1}`);
    await shot("10-relay");
    // FAULT CAUGHT: the screen is read once (a block Bitcoin makes while it is open never appears), or the block
    // before it is not marked as one a proof may now name.
    const next = side("mine");
    await shows("the relay's newest block, with nothing pressed", () => text(f.getByTestId("relay-height")), String(next.height));
    have = await rows();
    check(have[0][0] === next.height && have[0][1] === false, `the newest row is ${have[0]}`);
    check(have[1][0] === height && have[1][1] === true, `the row under it is ${have[1]}`);
    check((await f.locator('[data-testid="relay-block"]').first().locator("span").nth(1).getAttribute("title")) === next.id, "the newest row's hash is not the block's");
    // The i: what the relay is, in a few lines, and the write-up it links to.
    await f.getByTestId("relay-info").click();
    const note = f.getByRole("dialog");
    await shows("the i's note", () => text(note), (said) => said.includes("checks each one's proof of work") && said.includes("Read the write-up"));
    await note.getByRole("link", { name: "Read the write-up" }).click();
    await shows("the write-up's title", () => text(f.locator("h1")), "What you hold here");
    // FAULT CAUGHT: the write-up says the two holdings are the same kind of thing, or does not say who can move each.
    await shows("who can move each", () => text(f.getByTestId("about-compare")), (said) => said.includes("Only your keys, in your vault") && said.includes("2 of the bridge's 3 signers"));
    check((await f.locator("#relay-title").count()) === 1 && (await f.locator("#bridge-title").count()) === 1 && (await f.locator("#wallet-title").count()) === 1, "the write-up lacks a part");
    await shot("11-write-up");
    return `block ${next.height}, ${have.length} headers shown from block ${first}`;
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

await step(a, "opened at its own address (a typed address, a bookmark, a link), the app does not start there: the tab is handed to Home, with the app open at the same screen", async () => {
    // FAULT CAUGHT: the page's entry starts at the app's own address (gofractally/psibase#2892): the app draws
    // there, outside Home, with prompts of its own. (The last step: the tab is loaded anew by it.)
    await page.goto(`${originOf(APP)}/relay`);
    await shows("where the tab is", async () => `${new URL(page.url()).origin}${new URL(page.url()).pathname}`, `${HOME}/@${APP}/relay`);
    // FAULT CAUGHT: Home is reached, but with the app at its first screen: the place the person asked for is lost.
    await shows(
        "where the app's frame is",
        async () => {
            const f = frameOf(page, APP);
            return f ? `${new URL(f.url()).origin}${new URL(f.url()).pathname}` : "(the dock has no frame of the app)";
        },
        `${originOf(APP)}/relay`,
    );
    // (The page is drawn there: its first line is in the frame, whatever the vault asks before it shows the screen.)
    await shows("the app's first line, in the dock", async () => String((await frameOf(page, APP)?.getByTestId("places").count()) > 0), "true", 90000);
    await shot("11-own-address-is-home");
    return `the tab is at ${page.url()}`;
});

check(elsewhere.size === 0, `the wallet asked servers this script does not play: ${[...elsewhere]}`);
check(unplayed.size === 0, `the wallet asked a server for what this script does not answer: ${[...unplayed]}`);
await done();
