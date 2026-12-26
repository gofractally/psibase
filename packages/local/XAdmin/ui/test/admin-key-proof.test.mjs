// WHAT IS MADE FROM THE NODE ADMIN'S SECRET KEY, AND ITS PROOF
// (src/lib/admin-key-proof.ts; gofractally/psibase#3019).
//
// The numbers are not this file's: they are
// rust/node/psinode-vault/admin-key-vectors.json, written by that crate's
// test `admin_key_vectors`, which is the definition, and read by x-admin's
// test and the node's as well. This holds the page to it: the unlock secret
// and the sign-in key are each made from the 32 bytes under its own label,
// neither from the other and neither the 32 bytes themselves; the public
// key and the message a proof signs come out byte for byte; the signature
// verifies for what it was made for and for nothing else; and the sign-in
// key's private scalar is wiped when the proof is made.
//
// The two operations on the curve are Node's here (test/fixtures/admin-key/
// node-curve.mjs): the library the page signs with cannot be loaded where
// this runs. Everything else is the page's own code.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import crypto from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";

import { PROOF_INFO, SIGN_IN_INFO, keyIdentifier, keyProof, proofMessage, scalarFrom } from "../src/lib/admin-key-proof.ts";
import { unlockSecret } from "../src/lib/vault-box.ts";
import { nodeCurve, verifies } from "./fixtures/admin-key/node-curve.mjs";

const vectors = JSON.parse(readFileSync(new URL("../../../../../rust/node/psinode-vault/admin-key-vectors.json", import.meta.url), "utf8"));
const hex = (bytes) => Buffer.from(bytes).toString("hex");
const unhex = (text) => new Uint8Array(Buffer.from(text, "hex"));
/** The order of the P-256 group. */
const ORDER = "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551";
const said = (p) => ({ purpose: p.purpose, host: p.host, challenge: p.challenge, ...(p.box ? { box: unhex(p.box) } : {}) });

test("the labels are the definition's, and the two are not one", () => {
    assert.equal(SIGN_IN_INFO, vectors.labels.signIn);
    assert.equal(PROOF_INFO, vectors.labels.proof);
    assert.notEqual(vectors.labels.signIn, vectors.labels.unlock);
});

test("from the 32 bytes: the unlock secret under its label, the sign-in key under its own, neither from the other", async () => {
    assert.ok(vectors.keys.length >= 3);
    const one = vectors.proofs[0];
    for (const v of vectors.keys) {
        const key = unhex(v.key);
        const curve = nodeCurve();
        const proof = await keyProof(key, said(one), curve);
        // The public half, as the node keeps a passkey's (DER SubjectPublicKeyInfo), and the admin's identifier.
        assert.equal(proof.publicKey.length, 91, v.name);
        assert.equal(hex(proof.publicKey), v.publicKey, v.name);
        assert.equal(hex(await keyIdentifier(proof.publicKey)), v.identifier, v.name);
        // (The faults: the sign-in key made from the unlock secret, or the 32 bytes used as the key themselves.)
        assert.notEqual(hex(proof.publicKey), v.never.publicKeyIfMadeFromTheUnlockSecret, v.name);
        assert.notEqual(hex(proof.publicKey), v.never.publicKeyIfTheKeyWereTheScalar, v.name);
        // The unlock secret: what the page makes from a passkey's answer, from the same bytes.
        assert.equal(hex(await unlockSecret(key)), v.unlockSecret, v.name);
        assert.notEqual(v.unlockSecret, v.key);
        // The proof leaves the key as it was (whoever read it wipes it), and wipes the scalar it made from it.
        assert.equal(hex(key), v.key, v.name);
        assert.equal(curve.seen.length, 2, "the scalar is used for the public half and for the signature, and no more");
        for (const scalar of curve.seen) assert.equal(hex(scalar), "00".repeat(32), `${v.name}: the sign-in key's scalar was not wiped`);
        // Nothing of the key or of the unlock secret is in what the proof hands back.
        for (const out of [hex(proof.publicKey), hex(proof.signature)]) for (const secret of [v.key, v.unlockSecret]) assert.equal(out.includes(secret), false, v.name);
        assert.deepEqual(Object.keys(proof).sort(), ["publicKey", "signature"]);
    }
});

test("the sign-in key is the first of the label's outputs that is a number of the curve", async () => {
    // As `derive_key` of the vault crate: HKDF with the label and one more byte, a counter from 0, until the 32
    // bytes are a scalar (not zero, below the order). Nothing is reduced or changed to fit.
    const draws = ["00".repeat(32), ORDER, "ff".repeat(32), ORDER.slice(0, 63) + "0"];
    const asked = [];
    const given = [];
    const scalar = await scalarFrom(async (counter) => {
        asked.push(counter);
        const bytes = unhex(draws[counter]);
        given.push(bytes);
        return bytes;
    });
    assert.deepEqual(asked, [0, 1, 2, 3]);
    assert.equal(hex(scalar), ORDER.slice(0, 63) + "0");
    for (const dropped of given.slice(0, 3)) assert.equal(hex(dropped), "00".repeat(32), "an output that was not used was not wiped");
    // No counter left: said, and not a key.
    await assert.rejects(scalarFrom(async () => new Uint8Array(32)), /sign-in key/);
    // With the real outputs: the label, then the counter's one byte, the key as the input and no salt.
    const v = vectors.keys[0];
    const okm = new Uint8Array(crypto.hkdfSync("sha256", unhex(v.key), new Uint8Array(0), Buffer.concat([Buffer.from(vectors.labels.signIn), Buffer.from([0])]), 32));
    const point = await nodeCurve().publicPoint(okm);
    assert.equal(v.publicKey.endsWith(hex(point)), true);
});

test("what a proof signs: the label, the purpose, the host, the challenge and the hash of the box, byte for byte", async () => {
    assert.ok(vectors.proofs.length >= 5);
    const messages = new Set();
    for (const p of vectors.proofs) {
        const message = await proofMessage(p.purpose, p.host, p.challenge, p.box ? unhex(p.box) : undefined);
        assert.equal(hex(message), p.message, p.name);
        messages.add(p.message);
    }
    // Each of them another message: a proof for one is a proof for no other.
    assert.equal(messages.size, vectors.proofs.length);
    // No box is the hash of nothing, not an absent part.
    const none = vectors.proofs.find((p) => p.box === "");
    assert.ok(none);
    assert.equal(hex(await proofMessage(none.purpose, none.host, none.challenge, new Uint8Array(0))), none.message);
});

test("a proof is good for the purpose, host, challenge and box it was made for, and for nothing else", async () => {
    const valid = vectors.proofs.filter((p) => p.valid);
    assert.equal(valid.length, 1);
    const [made] = valid;
    const spki = unhex(vectors.keys.find((k) => k.key === made.key).publicKey);
    // The definition's own signature, as the file says of each case.
    for (const p of vectors.proofs) assert.equal(verifies(spki, unhex(p.message), unhex(p.signature)), p.valid, p.name);
    // The page's: r then s, 64 bytes, good for its own message and for none of the others.
    const proof = await keyProof(unhex(made.key), said(made), nodeCurve());
    assert.equal(proof.signature.length, 64);
    for (const p of vectors.proofs) assert.equal(verifies(spki, unhex(p.message), proof.signature), p.valid, `the page's proof: ${p.name}`);
    // Another key's proof is not this admin's.
    const other = await keyProof(unhex(vectors.keys[1].key), said(made), nodeCurve());
    assert.equal(verifies(spki, unhex(made.message), other.signature), false);
    assert.equal(verifies(other.publicKey, unhex(made.message), other.signature), true);
});

test("what is no key, or a curve that fails, makes no proof: said, the scalar wiped, and nothing of the key in the words", async () => {
    const one = said(vectors.proofs[0]);
    for (const not of [undefined, new Uint8Array(31), new Uint8Array(33), "66".repeat(32)]) await assert.rejects(keyProof(not, one, nodeCurve()), /secret key/, String(not));
    const key = unhex(vectors.keys[0].key);
    const seen = [];
    const broken = { publicPoint: async (scalar) => (seen.push(scalar), Promise.reject(new Error("the curve failed"))), sign: async () => new Uint8Array(64) };
    await assert.rejects(keyProof(key, one, broken), (e) => e.message === "the curve failed" && !e.message.includes(vectors.keys[0].key));
    assert.equal(seen.length, 1);
    assert.equal(hex(seen[0]), "00".repeat(32));
    // A curve that answers with what is not a point or not a signature is not taken at its word.
    await assert.rejects(keyProof(key, one, { publicPoint: async () => new Uint8Array(33), sign: async () => new Uint8Array(64) }), /public/);
    await assert.rejects(keyProof(key, one, { ...nodeCurve(), sign: async () => new Uint8Array(70) }), /signature/);
});
