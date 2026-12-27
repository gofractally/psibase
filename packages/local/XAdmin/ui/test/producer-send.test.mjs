// ONE TRANSACTION AS THE PRODUCER'S ACCOUNT (src/lib/producer-send.ts), in the
// order a signer works in (doc/consensus/claims.md, section 8): THE PERSON'S
// TOUCH FIRST, then the chain's signing head, once, and beside it WHICH CODE
// CHECKS THE KEY NOW (the node's list of key checkers, once), then build,
// what a key signs, the vault's signature, the push. Nothing a person waits
// on comes after the head is read.
//
// THE CLAIM NAMES ITS CHECKER BY THE HASH OF ITS CODE (gofractally/psibase#3412):
// the builder is handed the hash that the list read FOR THIS SENDING holds
// for the checker account of the key's type. Nothing of a list is kept from
// one sending to the next, and where the hash cannot be had nothing is built,
// signed or pushed.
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

import { accountNumber } from "../../../../user/CommonApi/common/packages/common-lib/src/account-number.ts";
import { NO_CHECKER, NO_CHECKERS_HERE } from "../../../../user/CommonApi/common/packages/common-lib/src/checkers.ts";
import { packTransaction, signatureBudget } from "../../../../user/CommonApi/common/packages/common-lib/src/transaction-bytes.ts";
import { sendAsProducer, signingHead } from "../src/lib/producer-send.ts";

const fromHex = (hex) => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const toHex = (bytes) => Buffer.from(bytes).toString("hex");

/** doc/consensus/vectors/signed-transaction.json. */
const FILE = JSON.parse(readFileSync(new URL("../../../../../doc/consensus/vectors/signed-transaction.json", import.meta.url), "utf8"));
/** The heads of the file: their members, and the bytes a node answers. */
const FILE_HEADS = FILE.signingHead;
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

/**
 * The public half of the key that signs for the producer's account, PEM, as the page has it of the vault
 * (src/lib/vault-key.ts): a P-256 key (a fixed one: the generator point), whose checker account is `verify-r1`.
 */
const KEY = "-----BEGIN PUBLIC KEY-----\nMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEaxfR8uEsQkf4vOblY6RA8ncDfYEt\n6zOg9KE5RdiYwpZP40Li/hp/m47n60p8D54WK84zV2sxXs7LtkBoN79R9Q==\n-----END PUBLIC KEY-----\n";
/** A hash of code: 32 bytes. */
const hashOf = (byte) => new Uint8Array(32).fill(byte);
/** The hash of the code the key's checker account holds, where a test says nothing else. */
const CHECKER = hashOf(0x5a);
/** A node's list of key checkers (common-lib checkers.ts `Checker`): `verify-r1` holds `r1`, among others and not first. */
const listOf = (r1) => [
    { account: accountNumber("verify-k1"), codeHash: hashOf(0x11) },
    { account: accountNumber("verify-r1"), codeHash: r1 },
    { account: accountNumber("another-checker"), codeHash: hashOf(0x33) },
];

/**
 * A sequenced transaction as the page's wasm builds one for the head and the checker's hash it is given
 * (wasm/wit/world.wit, `head` and `key-checker`).
 */
const built = (at, checker = CHECKER) =>
    packTransaction({
        tapos: { expiration: BigInt(at.timeSeconds), flags: 2, refBlockIndex: at.refBlockIndex, claimBudget: signatureBudget(at.claimGasLimit, at.claimGasSetup, 1) },
        actions: [{ sender: 7n, service: 8n, method: 9n, rawData: Uint8Array.of(1, 2, 3) }],
        claims: [{ verifier: checker, rawData: Uint8Array.of(4, 4) }],
    });

const TOUCH = { nonce: "the-nodes-nonce", box: "the-box" };
const PROOF = new Uint8Array(64).fill(9);

/**
 * A sending with every part stood in for. `log`: what was asked, in order. `over`: parts to put in the place of
 * the stand-ins. `development`: a test node, where no passkey is asked for. `checkers`: the list the node answers.
 */
const world = ({ development = false, head = HEAD, checkers = listOf(CHECKER), over = {} } = {}) => {
    const log = [];
    const seen = { builtFor: [], builtWith: [], signed: [], pushed: [], said: [] };
    const sending = {
        what: "Paying 5 to x-signup",
        producer: "prod",
        key: KEY,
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
        checkers: async () => {
            log.push("checkers");
            return checkers;
        },
        build: (at, checker) => {
            log.push("build");
            seen.builtFor.push(at);
            seen.builtWith.push(checker === undefined ? "no hash" : toHex(checker));
            return built(at, checker);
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

test("the touch comes first; then the head is read, once, and the list of key checkers, once; then it is built, signed and pushed", async () => {
    const { sending, log } = world();
    await sendAsProducer(sending);
    // (The faults: the head read before the passkey is asked for, as it was; the head read twice; the list not
    // asked for, as it was, or asked before the person said yes.)
    assert.deepEqual(log, ["touch", "head", "checkers", "build", "sign", "push"]);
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
    // (The fault: the head or the list read, or the transaction built, while the passkey's sheet is open or after it was dismissed.)
    assert.deepEqual(log, ["touch"]);
});

test("on a test node no passkey is asked for, and the vault is given no touch", async () => {
    const { sending, log, seen } = world({ development: true });
    await sendAsProducer(sending);
    assert.deepEqual(log, ["head", "checkers", "build", "sign", "push"]);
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
        assert.deepEqual(log, ["touch", "head", "checkers", "build", "sign"]);
    });

test("a transaction built for another block than the head's is not signed", async () => {
    const { sending, log } = world();
    sending.build = (at, checker) => {
        log.push("build");
        return built({ ...at, refBlockIndex: at.refBlockIndex + 1 }, checker);
    };
    await assert.rejects(sendAsProducer(sending), { message: "the transaction's header does not name the block it would be signed for" });
    // (The fault: signed by the id and the head's block, whatever the header names.)
    assert.deepEqual(log, ["touch", "head", "checkers", "build"]);
});

test("a transaction built with a claim of a longer fixed part is not signed; the same transaction in its plain form is", async () => {
    // The file's first transaction names the block of the file's first head, which is the head here.
    const first = FILE.transactions[0];
    assert.equal(first.tapos.refBlockIndex, HEAD.refBlockIndex);
    assert.equal(first.blockId, toHex(HEAD.refBlockId));
    // IN ITS PLAIN FORM it is signed by what the file says a key signs, and what is pushed is those bytes.
    const plain = world();
    plain.sending.build = () => {
        plain.log.push("build");
        return fromHex(first.transaction);
    };
    await sendAsProducer(plain.sending);
    assert.deepEqual(plain.log, ["touch", "head", "checkers", "build", "sign", "push"]);
    assert.deepEqual(plain.seen.signed, [{ signedHash: first.signedHash, touch: TOUCH }]);
    assert.deepEqual(plain.seen.pushed, [{ transaction: first.transaction, proofs: [toHex(PROOF)] }]);
    // WITH ITS CLAIM IN A LONGER FORM (`takenLonger`: the same claim is read, and a node takes the transaction) the
    // bytes are other bytes and so another transaction, which this sender did not form: nothing is signed or pushed.
    assert.equal(FILE.takenLonger.length, 4, "the cases of a claim with a longer fixed part");
    for (const longer of FILE.takenLonger) {
        assert.notEqual(longer.transaction, first.transaction, longer.name);
        const { sending, log, seen } = world();
        sending.build = () => {
            log.push("build");
            return fromHex(longer.transaction);
        };
        await assert.rejects(
            sendAsProducer(sending),
            { message: "not a packed transaction in its plain form: a signer signs only bytes it can show" },
            longer.name,
        );
        // (The fault: the sender hashes the bytes by itself, and signs what the reader of the plain form refuses.)
        assert.deepEqual(log, ["touch", "head", "checkers", "build"], longer.name);
        assert.deepEqual(seen.signed, [], longer.name);
        assert.deepEqual(seen.pushed, [], longer.name);
    }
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
    assert.deepEqual(log, ["touch", "head", "checkers", "build", "sign", "push"]);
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

// ------------------------------------------- which code checks the key

test("the builder is handed the hash that the node's list holds, at this sending, for the checker account of the key's type", async () => {
    const { sending, seen } = world({ checkers: listOf(hashOf(0xa1)) });
    await sendAsProducer(sending);
    // (The faults: no hash handed over, so that the builder names an account, as it did; the first entry's hash; an
    // entry of another account.)
    assert.deepEqual(seen.builtWith, [toHex(hashOf(0xa1))]);
});

test("what is signed and pushed is the transaction whose claim names that hash", async () => {
    const { sending, seen } = world({ checkers: listOf(hashOf(0xa1)) });
    await sendAsProducer(sending);
    const transaction = built({ refBlockIndex: HEAD.refBlockIndex, timeSeconds: Number(HEAD.headTime), claimGasLimit: HEAD.claimGasLimit, claimGasSetup: HEAD.claimGasSetup }, hashOf(0xa1));
    assert.deepEqual(seen.signed.map((s) => s.signedHash), [toHex(signedHashOf(transaction, HEAD.refBlockId))]);
    assert.deepEqual(seen.pushed.map((p) => p.transaction), [toHex(transaction)]);
});

test("nothing of a list is kept: the next sending asks the node again, and builds with what it answers then", async () => {
    // (The account's code was replaced between the two: the node lists another hash.)
    const answers = [listOf(hashOf(0xa1)), listOf(hashOf(0xb2))];
    const { sending, log, seen } = world();
    sending.checkers = async () => {
        log.push("checkers");
        return answers.shift();
    };
    await sendAsProducer(sending);
    await sendAsProducer(sending);
    // (The fault: the first sending's hash built into the second transaction, which the chain refuses.)
    assert.deepEqual(seen.builtWith, [toHex(hashOf(0xa1)), toHex(hashOf(0xb2))]);
    assert.deepEqual(log, ["touch", "head", "checkers", "build", "sign", "push", "touch", "head", "checkers", "build", "sign", "push"]);
});

const NOT_SIGNED_FOR_GOOD = "Nothing was signed, and pressing again will not change that.";
const NOT_SIGNED_AGAIN = "Nothing was signed: press again.";

test("a list with no entry for the key's checker account: said with the shared library's words, and nothing is built, signed or pushed", async () => {
    const { sending, log } = world({ checkers: listOf(CHECKER).filter((checker) => checker.account !== accountNumber("verify-r1")) });
    await assert.rejects(sendAsProducer(sending), {
        message: `Paying 5 to x-signup: this chain cannot check the key this node signs with (${NO_CHECKER}). ${NOT_SIGNED_FOR_GOOD}`,
    });
    // (The faults: another entry's hash taken; the account's number put in the hash's place; a claim of 32 zero bytes.)
    assert.deepEqual(log, ["touch", "head", "checkers"]);
});

for (const [what, thrown, words] of [
    ["has no such list", new Error(NO_CHECKERS_HERE), `this chain cannot check the key this node signs with (${NO_CHECKERS_HERE}). ${NOT_SIGNED_FOR_GOOD}`],
    [
        "answers something else than the list",
        new Error("the network did not say which code checks a key (503)"),
        `the node did not say which code checks the key it signs with (the network did not say which code checks a key (503)). ${NOT_SIGNED_AGAIN}`,
    ],
    ["is not reached", new TypeError("Failed to fetch"), `the node did not say which code checks the key it signs with (Failed to fetch). ${NOT_SIGNED_AGAIN}`],
])
    test(`a node that ${what}: said, with the words of whoever failed, and nothing is built, signed or pushed`, async () => {
        const { sending, log } = world();
        sending.checkers = async () => {
            log.push("checkers");
            throw thrown;
        };
        await assert.rejects(sendAsProducer(sending), { message: `Paying 5 to x-signup: ${words}` });
        // (The fault: a transaction built all the same, with a hash from before or with an account's number.)
        assert.deepEqual(log, ["touch", "head", "checkers"]);
    });

test("a key of no kind a chain checks: said before the person is asked for anything, and nothing is read", async () => {
    // (An Ed25519 public key, the example of RFC 8410: no verify service takes it.)
    const { sending, log } = world();
    sending.key = "-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAGb9ECWmEzf6FQbrBZ9w7lshQhqowtrbLDFw4rXAxZuE=\n-----END PUBLIC KEY-----\n";
    await assert.rejects(sendAsProducer(sending), { message: "The key this node holds for prod is of no kind a chain checks: nothing can be signed with it." });
    assert.deepEqual(log, []);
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

/**
 * A stand-in for the one reader of a head (common-lib signing-head.ts `readSigningHead`: the format library's
 * reader, which plain `node` does not load; its own tests are in the Supervisor page's suite). `seen`: the bytes it
 * was handed, each time, as hex. It answers `head`, or refuses in the words `refuses`.
 */
const reader = ({ head, refuses } = {}) => {
    const seen = [];
    return {
        seen,
        read: (bytes) => {
            seen.push(toHex(bytes));
            if (refuses !== undefined) throw new Error(refuses);
            return head;
        },
    };
};

for (const c of FILE_HEADS)
    test(`the signing head is read from the bytes the node answers: ${c.name}`, async () => {
        // (The reader is handed the node's bytes as they came, once, and what it answers is the head.)
        const head = headOf(c);
        const r = reader({ head });
        assert.equal(await signingHead(node(fromHex(c.packed)).ask, HEAD_AT, r.read), head);
        assert.deepEqual(r.seen, [c.packed]);
    });

test("the head is asked once, as bytes, and never of a cache", async () => {
    const n = node(fromHex(FILE_HEADS[0].packed));
    await signingHead(n.ask, HEAD_AT, reader({ head: HEAD }).read);
    assert.deepEqual(n.asked, [[HEAD_AT, { method: "GET", cache: "no-store", headers: { Accept: "application/octet-stream" } }]]);
});

test("a chain with no head yet (404: a node not booted) is said in words a person understands, not as bytes that could not be read", async () => {
    const r = reader({ refuses: "not a packed signing head" });
    await assert.rejects(signingHead(node("Not Found", 404).ask, HEAD_AT, r.read), {
        message: "This node's chain has no block yet: it has not been booted, or has not joined a network. There is nothing to sign for, and nothing was signed.",
    });
    assert.deepEqual(r.seen, []);
});

test("any other answer that is not ok is said with its status", async () => {
    const r = reader({ refuses: "not a packed signing head" });
    await assert.rejects(signingHead(node("", 503).ask, HEAD_AT, r.read), { message: "The chain did not say where its head is (503)." });
    assert.deepEqual(r.seen, []);
});

// (Which bytes the reader refuses, and in which words, is held by the reader's own tests. Here: what it refuses is
// said as the chain's answer not being one, in the reader's words, for the bytes the node answered.)
for (const [what, bytes, why] of [
    ["a byte short", fromHex(FILE_HEADS[0].packed).subarray(0, 66), "not a packed signing head"],
    ["with a byte after it", Uint8Array.of(...fromHex(FILE_HEADS[0].packed), 0), "not a packed signing head"],
    ["whose index does not name its block", Uint8Array.from(fromHex(FILE_HEADS[0].packed), (b, i) => (i === 13 ? b ^ 1 : b)), "a signing head whose index does not name its block"],
])
    test(`an answer that is no head (${what}) is said as the chain's answer not being one, with why, and nothing is signed`, async () => {
        const r = reader({ refuses: why });
        await assert.rejects(signingHead(node(bytes).ask, HEAD_AT, r.read), { message: `The chain's answer about its head is not one (${why}). Nothing was signed.` });
        assert.deepEqual(r.seen, [toHex(bytes)]);
    });
