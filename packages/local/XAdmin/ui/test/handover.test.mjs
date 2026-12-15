// The hand-over of the producer's account: a key's curve and short id, and
// what the page says in each standing.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import { createHash, generateKeyPairSync } from "node:crypto";
import test from "node:test";

import { curveOf, shortId } from "../src/lib/handover-block.ts";
import { insteadOfBootstrap, standingOf, standingWords } from "../src/lib/producer-standing.ts";

const der = (curve) => generateKeyPairSync("ec", { namedCurve: curve }).publicKey.export({ type: "spki", format: "der" });
const hex = (bytes) => Buffer.from(bytes).toString("hex");
const p256 = der("prime256v1");
const k1 = der("secp256k1");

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
