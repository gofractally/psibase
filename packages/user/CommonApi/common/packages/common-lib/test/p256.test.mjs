// P-256 from a private key held as bytes (src/p256.ts), against the node
// admin's secret key vectors (rust/node/psinode-vault/admin-key-vectors.json,
// written by that crate's test, which is the definition) and against Node's
// own crypto. The vector file does not hold a private key: each is made here
// as the file says it is made (HKDF-SHA256 of the key with the sign-in label
// and a counter byte), by Node. Runs on Node's built-in TypeScript support.
import assert from "node:assert/strict";
import crypto from "node:crypto";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { p256PublicPoint, p256SignDigest } from "../src/p256.ts";

const vectors = JSON.parse(
    readFileSync(
        new URL(
            "../../../../../../../rust/node/psinode-vault/admin-key-vectors.json",
            import.meta.url,
        ),
        "utf8",
    ),
);
const hex = (bytes) => Buffer.from(bytes).toString("hex");
const unhex = (text) => Uint8Array.from(Buffer.from(text, "hex"));
const sha256 = (data) => new Uint8Array(crypto.createHash("sha256").update(data).digest());

const N = 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551n;
const ORDER = N.toString(16).padStart(64, "0");

/** The sign-in key's private number, as the vector file describes it. */
const scalarOf = (key) => {
    for (let counter = 0; counter < 256; counter += 1) {
        const out = new Uint8Array(
            crypto.hkdfSync(
                "sha256",
                unhex(key),
                new Uint8Array(0),
                Buffer.concat([Buffer.from(vectors.labels.signIn), Buffer.from([counter])]),
                32,
            ),
        );
        const n = BigInt("0x" + hex(out));
        if (n > 0n && n < N) return out;
    }
    throw new Error("no scalar");
};
const verifies = (spki, message, signature) =>
    crypto.verify(
        "sha256",
        message,
        { key: crypto.createPublicKey({ key: Buffer.from(spki), format: "der", type: "spki" }), dsaEncoding: "ieee-p1363" },
        Buffer.from(signature),
    );

test("the public point of each vector's sign-in key is the one in its public key", () => {
    assert.ok(vectors.keys.length >= 3);
    for (const v of vectors.keys) {
        const scalar = scalarOf(v.key);
        const before = hex(scalar);
        const point = p256PublicPoint(scalar);
        assert.equal(point.length, 65, v.name);
        assert.equal(point[0], 4, v.name);
        assert.equal(v.publicKey.endsWith(hex(point)), true, v.name);
        assert.equal(v.publicKey.length, (26 + 65) * 2, v.name);
        // The caller's array is the caller's: not changed here.
        assert.equal(hex(scalar), before, v.name);
    }
});

test("a signature is r then s in the low form, and verifies for its message and no other", () => {
    for (const v of vectors.keys) {
        const scalar = scalarOf(v.key);
        const spki = unhex(v.publicKey);
        for (const p of vectors.proofs) {
            const message = unhex(p.message);
            const signature = p256SignDigest(scalar, sha256(message));
            assert.equal(signature.length, 64);
            assert.ok(BigInt("0x" + hex(signature.subarray(32))) <= N / 2n, "s is not in its low form");
            assert.equal(verifies(spki, message, signature), true, `${v.name}: ${p.name}`);
            for (const other of vectors.proofs)
                if (other.message !== p.message)
                    assert.equal(verifies(spki, unhex(other.message), signature), false, `${p.name} taken for ${other.name}`);
            // The same key and digest give the same signature: the nonce is not the page's randomness.
            assert.equal(hex(p256SignDigest(scalar, sha256(message))), hex(signature));
        }
    }
});

test("the vector's own signature is over the same message with the same key", () => {
    const made = vectors.proofs.find((p) => p.valid);
    const v = vectors.keys.find((k) => k.key === made.key);
    assert.equal(verifies(unhex(v.publicKey), unhex(made.message), unhex(made.signature)), true);
    assert.equal(verifies(unhex(v.publicKey), unhex(made.message), p256SignDigest(scalarOf(v.key), sha256(unhex(made.message)))), true);
});

test("what is no private key is refused: zero, the order and above it, another length; and a digest of another length", () => {
    const digest = sha256(Buffer.from("x"));
    for (const not of ["00".repeat(32), ORDER, "ff".repeat(32)]) {
        assert.throws(() => p256PublicPoint(unhex(not)), /not a P-256 private key/, not);
        assert.throws(() => p256SignDigest(unhex(not), digest), /not a P-256 private key/, not);
    }
    for (const not of [new Uint8Array(31), new Uint8Array(33), "01".repeat(32), undefined]) {
        assert.throws(() => p256PublicPoint(not), /32 bytes/);
        assert.throws(() => p256SignDigest(not, digest), /32 bytes/);
    }
    const one = unhex("00".repeat(31) + "01");
    assert.throws(() => p256SignDigest(one, new Uint8Array(31)), /digest is 32 bytes/);
    // The order less one is the largest private key there is.
    assert.equal(p256PublicPoint(unhex((N - 1n).toString(16))).length, 65);
});
