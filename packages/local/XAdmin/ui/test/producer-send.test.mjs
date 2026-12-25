// ONE TRANSACTION AS THE PRODUCER'S ACCOUNT (src/lib/producer-send.ts), in the
// order a signer works in (doc/consensus/claims.md, section 8): THE PERSON'S
// TOUCH FIRST, then the chain's signing head, once, then build, what a key
// signs, the vault's signature, the push. Nothing a person waits on comes
// after the head is read.
//
// The page's wasm, the vault and the node are stood in for here: each writes
// what it was asked into one log, in order. The transaction the stand-in
// builder makes is packed with the shared library's module; what the vault
// is asked to sign is worked out again here with node's own SHA-256.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import crypto from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";

import { packTransaction, signatureBudget } from "../../../../user/CommonApi/common/packages/common-lib/src/transaction-bytes.ts";
import { sendAsProducer, signingHead } from "../src/lib/producer-send.ts";

const fromHex = (hex) => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const toHex = (bytes) => Buffer.from(bytes).toString("hex");

/** The heads of doc/consensus/vectors/signed-transaction.json, read from the file: their members, and the bytes a node answers. */
const FILE_HEADS = JSON.parse(readFileSync(new URL("../../../../../doc/consensus/vectors/signed-transaction.json", import.meta.url), "utf8")).signingHead;
assert.ok(FILE_HEADS.length > 0, "the vector file has no case of a signing head");
const headOf = (c) => ({
    headNum: c.headNum,
    headTime: BigInt(c.headTime),
    refBlockIndex: c.refBlockIndex,
    refBlockNum: c.refBlockNum,
    refBlockId: fromHex(c.refBlockId),
    isFinal: c.isFinal,
    claimGasLimit: BigInt(c.claimGasLimit),
    claimGasSetup: BigInt(c.claimGasSetup),
});
const HEAD = headOf(FILE_HEADS[0]);

/** What a key signs, in the rule's own words (claims.md, section 3): SHA-256 of the tag, the named block's whole id, the transaction's id. */
const signedHashOf = (transaction, blockId) => {
    const id = crypto.createHash("sha256").update(transaction).digest();
    return crypto.createHash("sha256").update(Buffer.concat([Buffer.from("psibase:transaction:v1", "ascii"), blockId, id])).digest();
};

/** A sequenced transaction as the page's wasm builds one for the head it is given (wasm/wit/world.wit, `head`). */
const built = (at) =>
    packTransaction({
        tapos: { expiration: BigInt(at.timeSeconds), flags: 2, refBlockIndex: at.refBlockIndex, claimBudget: signatureBudget(at.claimGasLimit, at.claimGasSetup, 1) },
        actions: [{ sender: 7n, service: 8n, method: 9n, rawData: Uint8Array.of(1, 2, 3) }],
        claims: [{ verifier: new Uint8Array(8).fill(5), rawData: Uint8Array.of(4, 4) }],
    });

const TOUCH = { nonce: "the-nodes-nonce", box: "the-box" };
const PROOF = new Uint8Array(64).fill(9);

/**
 * A sending with every part stood in for. `log`: what was asked, in order. `over`: parts to put in the place of
 * the stand-ins. `development`: a test node, where no passkey is asked for.
 */
const world = ({ development = false, head = HEAD, over = {} } = {}) => {
    const log = [];
    const seen = { builtFor: [], signed: [], pushed: [], said: [] };
    const sending = {
        what: "Paying 5 to x-signup",
        producer: "prod",
        ...(development
            ? {}
            : {
                  touch: async () => {
                      log.push("touch");
                      return TOUCH;
                  },
              }),
        head: async () => {
            log.push("head");
            return head;
        },
        build: (at) => {
            log.push("build");
            seen.builtFor.push(at);
            return built(at);
        },
        sign: async (signedHash, touch) => {
            log.push("sign");
            seen.signed.push({ signedHash: toHex(signedHash), touch });
            return [PROOF];
        },
        push: async (transaction, proofs) => {
            log.push("push");
            seen.pushed.push({ transaction: toHex(transaction), proofs: proofs.map(toHex) });
            return {};
        },
        progress: (words) => seen.said.push(words),
        ...over,
    };
    return { sending, log, seen };
};

test("the touch comes first; then the head is read, once; then it is built, signed and pushed", async () => {
    const { sending, log } = world();
    await sendAsProducer(sending);
    // (The faults: the head read before the passkey is asked for, as it was; the head read twice.)
    assert.deepEqual(log, ["touch", "head", "build", "sign", "push"]);
});

test("a person who does not touch is asked nothing more of: the head is never read", async () => {
    const { sending, log } = world({
        over: {
            touch: async () => {
                log.push("touch");
                throw new Error("The browser gave no passkey.");
            },
        },
    });
    await assert.rejects(sendAsProducer(sending), /The browser gave no passkey/);
    // (The fault: the head read, or the transaction built, while the passkey's sheet is open or after it was dismissed.)
    assert.deepEqual(log, ["touch"]);
});

test("on a test node no passkey is asked for, and the vault is given no touch", async () => {
    const { sending, log, seen } = world({ development: true });
    await sendAsProducer(sending);
    assert.deepEqual(log, ["head", "build", "sign", "push"]);
    // (The fault: a touch made up where none was asked for.)
    assert.deepEqual(seen.signed.map((s) => s.touch), [undefined]);
});

test("the builder is given the block to name, the head's time in seconds and the pair the budget is counted in", async () => {
    // (A head under another pair than the one a chain starts with: a page that kept that pair as its own would give it here.)
    const head = { ...HEAD, claimGasLimit: 3n * HEAD.claimGasLimit, claimGasSetup: HEAD.claimGasSetup + 7n };
    const { sending, seen } = world({ head });
    await sendAsProducer(sending);
    // (The faults: this computer's clock for the time; a pair that is a constant of the page.)
    assert.deepEqual(seen.builtFor, [{ refBlockIndex: head.refBlockIndex, timeSeconds: Number(head.headTime), claimGasLimit: head.claimGasLimit, claimGasSetup: head.claimGasSetup }]);
});

test("the vault is asked to sign signedHash, for the whole id of the block the head names, with the touch that was made", async () => {
    const { sending, seen } = world();
    await sendAsProducer(sending);
    const transaction = built({ refBlockIndex: HEAD.refBlockIndex, timeSeconds: Number(HEAD.headTime), claimGasLimit: HEAD.claimGasLimit, claimGasSetup: HEAD.claimGasSetup });
    // (The faults: the transaction's id signed, as it was; signed for no block.)
    assert.deepEqual(seen.signed.map((s) => s.signedHash), [toHex(signedHashOf(transaction, HEAD.refBlockId))]);
    // (The fault: the vault asked without the touch.)
    assert.deepEqual(seen.signed.map((s) => s.touch), [TOUCH]);
});

test("what is pushed is the transaction that was built, with the vault's one proof", async () => {
    const { sending, seen } = world();
    await sendAsProducer(sending);
    const transaction = built({ refBlockIndex: HEAD.refBlockIndex, timeSeconds: Number(HEAD.headTime), claimGasLimit: HEAD.claimGasLimit, claimGasSetup: HEAD.claimGasSetup });
    assert.deepEqual(seen.pushed, [{ transaction: toHex(transaction), proofs: [toHex(PROOF)] }]);
});

for (const [what, proofs] of [
    ["no signature", []],
    ["two", [PROOF, PROOF]],
    ["one that is not 64 bytes", [PROOF.subarray(0, 63)]],
])
    test(`a vault that gives ${what}: nothing is pushed`, async () => {
        const { sending, log } = world({ over: {} });
        sending.sign = async () => {
            log.push("sign");
            return proofs;
        };
        await assert.rejects(sendAsProducer(sending), { message: "The node's vault gave no signature." });
        assert.deepEqual(log, ["touch", "head", "build", "sign"]);
    });

test("a transaction built for another block than the head's is not signed", async () => {
    const { sending, log } = world();
    sending.build = (at) => {
        log.push("build");
        return built({ ...at, refBlockIndex: at.refBlockIndex + 1 });
    };
    await assert.rejects(sendAsProducer(sending), { message: "the transaction's header does not name the block it would be signed for" });
    // (The fault: signed by the id and the head's block, whatever the header names.)
    assert.deepEqual(log, ["touch", "head", "build"]);
});

test("the chain's refusal is told with what was being done, and nothing signs again by itself", async () => {
    // (What a chain says of a transaction that names a block it does not hold: the node and Transact say it in the same words.)
    const refusal = "the transaction names a block this chain does not hold";
    const { sending, log } = world();
    sending.push = async () => {
        log.push("push");
        return { error: refusal };
    };
    await assert.rejects(sendAsProducer(sending), { message: `Paying 5 to x-signup: ${refusal}` });
    // (The fault: after a refusal that names another block, the head read again and the vault asked again.)
    assert.deepEqual(log, ["touch", "head", "build", "sign", "push"]);
});

test("the page is told what is being done: the touch asked for by the producer's name, then the wait for a block", async () => {
    const { sending, seen } = world();
    await sendAsProducer(sending);
    assert.deepEqual(seen.said, ["Paying 5 to x-signup: touch your passkey to sign as prod.", "Paying 5 to x-signup: sent, waiting for a block."]);
    const dev = world({ development: true });
    await sendAsProducer(dev.sending);
    // (The fault: a passkey asked for in words on a node that has none.)
    assert.deepEqual(dev.seen.said, ["Paying 5 to x-signup.", "Paying 5 to x-signup: sent, waiting for a block."]);
});

// ------------------------------------------------------------ the head

const HEAD_AT = "https://transact.node.example/common/tapos/head";
/** A node that answers the head with `bytes` and `status`; `asked`: every asking. */
const node = (bytes, status = 200) => {
    const asked = [];
    return {
        asked,
        ask: async (address, init) => {
            asked.push([address, init]);
            return new Response(bytes, { status });
        },
    };
};

for (const c of FILE_HEADS)
    test(`the signing head is read from the bytes the node answers: ${c.name}`, async () => {
        assert.deepEqual(await signingHead(node(fromHex(c.packed)).ask, HEAD_AT), headOf(c));
    });

test("the head is asked once, as bytes, and never of a cache", async () => {
    const n = node(fromHex(FILE_HEADS[0].packed));
    await signingHead(n.ask, HEAD_AT);
    assert.deepEqual(n.asked, [[HEAD_AT, { method: "GET", cache: "no-store", headers: { Accept: "application/octet-stream" } }]]);
});

test("a chain with no head yet (404: a node not booted) is said in words a person understands, not as bytes that could not be read", async () => {
    await assert.rejects(signingHead(node("Not Found", 404).ask, HEAD_AT), {
        message: "This node's chain has no block yet: it has not been booted, or has not joined a network. There is nothing to sign for, and nothing was signed.",
    });
});

test("any other answer that is not ok is said with its status", async () => {
    await assert.rejects(signingHead(node("", 503).ask, HEAD_AT), { message: "The chain did not say where its head is (503)." });
});

for (const [what, bytes, why] of [
    ["a byte short", fromHex(FILE_HEADS[0].packed).subarray(0, 66), "not a packed signing head"],
    ["with a byte after it", Uint8Array.of(...fromHex(FILE_HEADS[0].packed), 0), "not a packed signing head"],
    ["whose index does not name its block", Uint8Array.from(fromHex(FILE_HEADS[0].packed), (b, i) => (i === 13 ? b ^ 1 : b)), "a signing head whose index does not name its block"],
])
    test(`an answer that is no head (${what}) is said as the chain's answer not being one, with why, and nothing is signed`, async () => {
        await assert.rejects(signingHead(node(bytes).ask, HEAD_AT), { message: `The chain's answer about its head is not one (${why}). Nothing was signed.` });
    });
