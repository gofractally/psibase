// The hand-over of the producer's account: the pasted block, a key's short
// id, and what the page says in each standing.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import { createHash, generateKeyPairSync } from "node:crypto";
import test from "node:test";

import { curveOf, parseHandoverBlock, shortId } from "../src/lib/handover-block.ts";
import { insteadOfBootstrap, standingOf, standingWords } from "../src/lib/producer-standing.ts";

const der = (curve) => generateKeyPairSync("ec", { namedCurve: curve }).publicKey.export({ type: "spki", format: "der" });
const hex = (bytes) => Buffer.from(bytes).toString("hex");
const p256 = der("prime256v1");
const k1 = der("secp256k1");
const block = (change = {}) => JSON.stringify({ account: "prod", owner: { key: hex(p256), seq: "0" }, active: { key: hex(k1), seq: "7" }, ...change });

test("the one-line block of the sign-in page is read: the account, two keys as bytes, their numbers", () => {
    const read = parseHandoverBlock(`  ${block()}\n`, "prod");
    assert.equal(read.account, "prod");
    assert.deepEqual(Buffer.from(read.owner.key), p256);
    assert.deepEqual(Buffer.from(read.active.key), k1);
    assert.deepEqual([read.owner.seq, read.active.seq], [0n, 7n]);
    // The same key as owner and active is the chain's to allow.
    assert.equal(parseHandoverBlock(block({ active: { key: hex(p256), seq: "0" } }), "prod").active.seq, 0n);
});

// FAULT: keys of another account set on this node's producer account (the person asked the sign-in page for
// another name): the hand-over would give the account to keys nobody derives for it.
test("a block for another account is refused, saying which account this node's is", () => {
    assert.throws(() => parseHandoverBlock(block({ account: "alice" }), "prod"), /These keys are for the account alice\. This node's producer account is prod/);
});

// FAULTS: text that is not the block taken for one; a number where a string of digits is said (the shape is the
// sign-in page's: one place); upper-case or odd hex; bytes that are no key of a kind the chain verifies.
test("anything that is not that shape is refused in words", () => {
    for (const [text, why] of [
        ["", /copy the whole block again/],
        ["prod", /copy the whole block again/],
        ["[1]", /copy the whole block again/],
        [JSON.stringify({ owner: {}, active: {} }), /names no account/],
        [block({ owner: undefined }), /no owner key/],
        [block({ owner: { key: hex(p256), seq: 0 } }), /owner key's number .* not a string of digits/],
        [block({ active: { key: hex(k1), seq: "-1" } }), /active key's number/],
        [block({ owner: { key: hex(p256).toUpperCase(), seq: "0" } }), /owner key is not written as lowercase hex/],
        [block({ owner: { key: hex(p256).slice(1), seq: "0" } }), /lowercase hex/],
        [block({ active: { key: "00".repeat(40), seq: "0" } }), /active key is not a P-256 or secp256k1 public key/],
        [block({ active: { key: hex(der("secp384r1")), seq: "0" } }), /not a P-256 or secp256k1/],
    ])
        assert.throws(() => parseHandoverBlock(text, "prod"), why, text.slice(0, 60));
});

test("a key's curve is read from its DER, compressed point or not", () => {
    assert.equal(curveOf(p256), "P-256");
    assert.equal(curveOf(k1), "secp256k1");
    // (A compressed secp256k1 key, as the Vault writes one: the fixed 23 bytes, then 02 or 03 and x.)
    const compressed = Buffer.concat([Buffer.from("3036301006072a8648ce3d020106052b8104000a032200", "hex"), Buffer.from([2]), k1.subarray(k1.length - 64, k1.length - 32)]);
    assert.equal(curveOf(compressed), "secp256k1");
    assert.equal(curveOf(compressed.subarray(0, compressed.length - 1)), undefined);
});

// FAULT: an id the sign-in page cannot show the same (another hash, another part of it, another grouping).
test("the short id is the first 8 hex characters of SHA-256 over the DER bytes, in two groups of four", async () => {
    const whole = createHash("sha256").update(p256).digest("hex");
    assert.equal(await shortId(new Uint8Array(p256)), `${whole.slice(0, 4)} ${whole.slice(4, 8)}`);
    assert.match(await shortId(new Uint8Array(k1)), /^[0-9a-f]{4} [0-9a-f]{4}$/);
});

// FAULT: a button offered for what the chain will refuse (after the hand-over the node's key signs for nothing).
test("the three standings, and what a bootstrap control says in each", () => {
    assert.equal(standingOf("auth-delg", false), "held");
    assert.equal(standingOf("auth-sig", true), "handed-over");
    assert.equal(standingOf("auth-sig", false), "other");
    assert.equal(standingOf("auth-any", false), "other");
    assert.equal(standingOf(undefined, false), "other");

    assert.equal(insteadOfBootstrap("held", "prod"), undefined);
    assert.equal(insteadOfBootstrap(undefined, "prod"), undefined);
    assert.equal(insteadOfBootstrap("handed-over", "prod"), "The producer account is yours now: send from your Wallet as prod.");
    assert.match(insteadOfBootstrap("other", "prod"), /does not hold the producer account prod/);

    assert.match(standingWords("held", "prod"), /^prod is held by this node/);
    assert.equal(standingWords("handed-over", "prod"), 'prod is handed over to your passkey. To enter Home as prod: open Home, press "Sign in", type prod, press "Log in" and use that passkey.');
});
