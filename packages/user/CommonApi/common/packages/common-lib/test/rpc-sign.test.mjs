// The library's own signer (src/rpc.ts `signTransaction`; doc/consensus/claims.md, section 8): a transaction is
// signed FOR THE HEAD it is given: its header takes that head's index and the budget for its signatures, and each
// key signs the hash for that head's block and the transaction's id. The head and the transaction are the vector
// file's (read, not copied); the node's packer is stood in for by a function that answers that transaction's bytes.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { register } from "node:module";
import { afterEach, test } from "node:test";
import elliptic from "elliptic";
import hashJs from "hash.js";

// (rpc.ts names its neighbours as the bundler finds them, without `.ts`.)
register(
    `data:text/javascript,${encodeURIComponent(`
        export async function resolve(specifier, context, next) {
            if (/^\\.\\/[a-z-]+$/.test(specifier) && context.parentURL?.includes("/common-lib/src/")) return next(specifier + ".ts", context);
            return next(specifier, context);
        }
    `)}`,
);
globalThis.window ??= { location: new URL("https://tokens.psibase.test/") };
const rpc = await import("../src/rpc.ts");
const { KeyType } = await import("../src/key-conversions.ts");
const { readSigningHead } = await import("../src/transaction-bytes.ts");

const file = JSON.parse(readFileSync(new URL("../../../../../../../doc/consensus/vectors/signed-transaction.json", import.meta.url), "utf8"));
const unhex = (text) => Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const HEAD = readSigningHead(unhex(file.signingHead[0].packed));
// A transaction signed for that head: it names block 387 by the index 3.
const ONE = file.transactions.find((c) => c.name === "one action, one claim, a recent block");

const key = { keyType: KeyType.k1, keyPair: new elliptic.ec("secp256k1").keyFromPrivate(hashJs.sha256().update("a signer's key").digest()) };
const rs = (hex) => ({ r: hex.slice(0, 64), s: hex.slice(64) });
const ASKED = { tapos: { expiration: "2027-01-15T08:00:08Z", flags: 0, refBlockIndex: 0, claimBudget: 0 }, actions: [{ sender: "alice", service: "tokens", method: "credit", rawData: "00" }] };

const realFetch = globalThis.fetch;
afterEach(() => {
    globalThis.fetch = realFetch;
});
/** The node's packer answers `packed` for whatever it is asked to pack; what it was asked is written to `seen`. */
const packer = (packed, seen = []) => {
    globalThis.fetch = async (url, init) => {
        seen.push([String(url), JSON.parse(init.body)]);
        return new Response(packed, { status: 200 });
    };
    return seen;
};

test("the header takes the head's index and the budget for the keys, and each key signs the hash for the head's block and the id", async () => {
    const seen = packer(unhex(ONE.transaction));
    const signed = await rpc.signTransaction("https://net.example/", ASKED, [key], HEAD);
    // One signature under this head's pair is the pattern 12231 (test/transaction-bytes.test.mjs).
    assert.deepEqual([seen.map(([url, json]) => [url, json.tapos]), signed.transaction.tapos], [
        [["https://net.example/common/pack/Transaction", { expiration: "2027-01-15T08:00:08Z", flags: 0, refBlockIndex: 3, claimBudget: 12231 }]],
        { expiration: "2027-01-15T08:00:08Z", flags: 0, refBlockIndex: 3, claimBudget: 12231 },
    ]);
    // The proof is over the file's hash for block 387 and this transaction; it is not over the bare id.
    const over = (digest) => key.keyPair.verify([...unhex(digest)], rs(signed.proofs[0]));
    assert.deepEqual([over(ONE.signedHash), over(ONE.id)], [true, false]);
});

test("a transaction whose packed header does not name the head's block is not signed", async () => {
    // The packer answers a transaction that names the index 3; the head given names its block by another.
    packer(unhex(ONE.transaction));
    await assert.rejects(rpc.signTransaction("https://net.example/", ASKED, [key], { ...HEAD, refBlockIndex: 4 }), /^Error: the transaction's header does not name the block it would be signed for$/);
});

test("where the chain's limit does not cover the keys' signatures nothing is packed and nothing is signed", async () => {
    const seen = packer(unhex(ONE.transaction));
    await assert.rejects(rpc.signTransaction("https://net.example/", ASKED, [key], { ...HEAD, claimGasLimit: 10_000_000n }), /^Error: the chain's limit for proofs does not cover one signature$/);
    assert.deepEqual(seen, []);
});

test("a transaction signed with no key states the budget 0 and carries no proof", async () => {
    const seen = packer(unhex(file.transactions.find((c) => c.name === "no claim").transaction));
    const signed = await rpc.signTransaction("https://net.example/", ASKED, [], { ...HEAD, refBlockIndex: file.transactions.find((c) => c.name === "no claim").tapos.refBlockIndex });
    assert.deepEqual([seen[0][1].tapos.claimBudget, seen[0][1].claims, signed.proofs], [0, [], []]);
});

// ---- a key never goes to a log (src/rpc.ts `signAndPushTransactionToBlock`) ----

const { wifEncode } = await import("../src/wif.ts");
// A second key, given as text (WIF), as a page that keeps a key file gives it.
const TEXT_SECRET = Uint8Array.from(hashJs.sha256().update("a signer's key, as text").digest());
const TEXT_KEY = wifEncode(TEXT_SECRET);
/** What must be nowhere in a log: the key's text, and each key's private number (hex, as a big number says it). */
const SECRETS = [TEXT_KEY, Buffer.from(TEXT_SECRET).toString("hex").replace(/^0+/, ""), key.keyPair.getPrivate("hex").replace(/^0+/, "")];
const IN_BLOCK = { level: "block", outcome: "ok", block: { number: 391, id: "ab".repeat(32) } };

/** Everything that can be reached from what was written to the console: each object once, and every text (bytes and big numbers as hex). */
const reached = (roots) => {
    const objects = new Set();
    const texts = [];
    const visit = (value) => {
        if (typeof value === "string") texts.push(value);
        else if (typeof value === "bigint") texts.push(value.toString(16));
        else if (value !== null && typeof value === "object" && !objects.has(value)) {
            objects.add(value);
            if (value instanceof Error) texts.push(String(value.message), String(value.stack));
            if (ArrayBuffer.isView(value)) return void texts.push(Buffer.from(value.buffer, value.byteOffset, value.byteLength).toString("hex"));
            // (A big number of the curve library, which is how it keeps a private key.)
            if (Array.isArray(value.words) && typeof value.toString === "function") texts.push(value.toString(16));
            for (const name of Object.keys(value)) visit(value[name]);
        }
    };
    roots.forEach(visit);
    return { objects, texts };
};

test("a key never goes to a log: nothing written to the console while a transaction is signed and pushed holds a private key, as text, as a number or as a key pair", async () => {
    globalThis.fetch = async (url) => {
        const at = new URL(String(url)).pathname;
        if (at === "/common/pack/Transaction") return new Response(unhex(ONE.transaction), { status: 200 });
        if (at === "/common/pack/SignedTransaction") return new Response(Uint8Array.of(1, 2, 3), { status: 200 });
        if (at === "/push_transaction") return new Response(JSON.stringify(IN_BLOCK), { status: 200 });
        throw new Error(`the node was asked ${at}`);
    };
    const said = [];
    const real = {};
    for (const name of ["log", "info", "warn", "error", "debug"]) {
        real[name] = console[name];
        console[name] = (...args) => void said.push(...args);
    }
    let reply;
    try {
        reply = await rpc.signAndPushTransactionToBlock("https://net.example/", ASKED, [TEXT_KEY, key], HEAD);
    } finally {
        Object.assign(console, real);
    }
    const logged = reached(said);
    // (It was signed and pushed, and the log still says which transaction.)
    assert.deepEqual([reply, logged.objects.has(ASKED)], [IN_BLOCK, true]);
    assert.deepEqual(
        [logged.texts.filter((text) => SECRETS.some((secret) => text.includes(secret))), [...logged.objects].filter((o) => o === key || (typeof o.getPrivate === "function" && o.priv)).length],
        [[], 0],
    );
});
