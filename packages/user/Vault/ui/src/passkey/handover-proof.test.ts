// Proof of possession for a hand-over (handover-proof.ts): the digest to the byte, against values worked out by hand
// with another tool (Python's hashlib over the bytes as the head of handover-proof.ts writes them); the two
// signatures, held against the two public keys that are given with them; and who the vault signs for.
import { secp256k1 } from "@noble/curves/secp256k1";
import { describe, expect, it } from "vitest";

import { accountNumber, activeSecret, bytesToHex, guestSecret, hexToBytes, ownerSecret, publicKeyHex, rootFrom } from "./account-keys";
import { HandoverProofRefused, handoverDigest, handoverKeys } from "./handover-proof";

const CHAIN = Uint8Array.from({ length: 32 }, (_, i) => i);
const STATE = "0123456789abcdefghijklmnopqrstuvwxyzABCDEF_-";

/** What a use of the passkey whose secret is `prf` unlocks on `chain`: as `unlockWith` makes it. */
const unlockedBy = (prf: Uint8Array, chain = CHAIN) => {
    const root = rootFrom(chain, prf);
    return { chainId: chain.slice(), root, guest: { publicKey: publicKeyHex(guestSecret(chain, root)) } };
};
/** The curve point of a key as the vault writes one: the last 33 bytes of its DER. */
const pointOf = (spkiHex: string) => hexToBytes(spkiHex).slice(-33);
const verifies = (signature: string, digest: Uint8Array, spkiHex: string) => secp256k1.verify(hexToBytes(signature), digest, pointOf(spkiHex), { lowS: true });

describe("the digest a hand-over's keys sign", () => {
    it("is SHA-256 of the domain, a zero byte, the chain id, the account and the request's value, each of the two with its length before it", () => {
        expect(bytesToHex(handoverDigest(CHAIN, "prod", STATE))).toBe("700a2eebece945db634380d5baca0731eaf28a1f3be50a7bd185a39ae8463d48");
        expect(bytesToHex(handoverDigest(CHAIN, "prod", "0123456789abcdef"))).toBe("d9a2dc551707b51807f9d1c0fbef17bad42424f37a80c8896ce217b0b4925dbf");
        expect(bytesToHex(handoverDigest(CHAIN, "alice-1", STATE))).toBe("431d0bc3ebe44f73a6338e74b8ac9ef801a197f1e0344a0aea955a66001612e9");
    });
    it("is made for nothing that is not an account's name, a request's value, or a chain id", () => {
        for (const state of ["", "short", "a".repeat(15), "a".repeat(65), `${"a".repeat(16)} `, `${"a".repeat(16)}=`, `${"a".repeat(16)}\n`])
            expect(() => handoverDigest(CHAIN, "prod", state), JSON.stringify(state)).toThrow(HandoverProofRefused);
        for (const account of ["", "Prod", "not a name"]) expect(() => handoverDigest(CHAIN, account, STATE), account).toThrow(HandoverProofRefused);
        expect(() => handoverDigest(CHAIN.slice(1), "prod", STATE)).toThrow(HandoverProofRefused);
    });
});

describe("the account's keys with their proof", () => {
    const prf = new Uint8Array(64).fill(0x5a);
    const kept = unlockedBy(prf);
    const given = handoverKeys(kept, "prod", STATE, kept.guest.publicKey);

    it("are the account's two keys at 0/0, and each one's signature over the digest verifies under ITS key and not under the other", () => {
        const n = accountNumber("prod");
        const owner = ownerSecret(kept.chainId, kept.root, n, 0n);
        expect(given.owner).toEqual({ key: publicKeyHex(owner), seq: "0" });
        expect(given.active).toEqual({ key: publicKeyHex(activeSecret(kept.chainId, kept.root, n, 0n, 0n)), seq: "0" });
        expect(given.owner.key).not.toBe(given.active.key);
        const digest = handoverDigest(CHAIN, "prod", STATE);
        expect(verifies(given.proof.owner, digest, given.owner.key)).toBe(true);
        expect(verifies(given.proof.active, digest, given.active.key)).toBe(true);
        expect(verifies(given.proof.owner, digest, given.active.key)).toBe(false);
        expect(verifies(given.proof.active, digest, given.owner.key)).toBe(false);
    });
    it("are written as r then s, 128 characters of lowercase hex, with s in the lower half; and are the same every time", () => {
        for (const signature of [given.proof.owner, given.proof.active]) {
            expect(signature).toMatch(/^[0-9a-f]{128}$/);
            expect(BigInt(`0x${signature.slice(64)}`) <= secp256k1.CURVE.n / 2n).toBe(true);
        }
        expect(handoverKeys(kept, "prod", STATE, kept.guest.publicKey)).toEqual(given);
    });
    it("verify for this account, this value and this chain only", () => {
        // (What a verifier that was asked by another request, for another account, or on another chain rebuilds.)
        for (const digest of [handoverDigest(CHAIN, "prod", `${STATE.slice(0, -1)}A`), handoverDigest(CHAIN, "prodx", STATE), handoverDigest(new Uint8Array(32).fill(9), "prod", STATE)]) {
            expect(verifies(given.proof.owner, digest, given.owner.key)).toBe(false);
            expect(verifies(given.proof.active, digest, given.active.key)).toBe(false);
        }
        // (And the vault, asked for another value, gives the same keys with other signatures.)
        const other = handoverKeys(kept, "prod", "another-value-0001", kept.guest.publicKey);
        expect([other.owner, other.active]).toEqual([given.owner, given.active]);
        expect(other.proof.owner).not.toBe(given.proof.owner);
        expect(other.proof.active).not.toBe(given.proof.active);
    });
    it("are refused where what was unlocked is not the passkey the browser is signed in with", () => {
        const stranger = unlockedBy(new Uint8Array(64).fill(0x11));
        expect(() => handoverKeys(kept, "prod", STATE, stranger.guest.publicKey)).toThrow(HandoverProofRefused);
        expect(() => handoverKeys(kept, "prod", STATE, "")).toThrow(HandoverProofRefused);
        expect(() => handoverKeys({ ...kept, guest: { publicKey: "" } }, "prod", STATE, "")).toThrow(HandoverProofRefused);
        expect(() => handoverKeys(kept, "prod", "short", kept.guest.publicKey)).toThrow(HandoverProofRefused);
    });
    it("THE VECTOR a verifier elsewhere is tested with", () => {
        expect({ chainId: bytesToHex(CHAIN), account: "prod", state: STATE, ...given }).toEqual(VECTOR);
    });
});

/** chain id 00..1f; the secret W 64 bytes of 0x5a; the account `prod`. */
const VECTOR = {
    chainId: "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
    account: "prod",
    state: STATE,
    owner: { key: "3036301006072a8648ce3d020106052b8104000a03220003ae9db95f99156a9c9afb09a523a61c27c3b8e6c57421e92580a6b5d21b359233", seq: "0" },
    active: { key: "3036301006072a8648ce3d020106052b8104000a03220002abcf3028dedfcf8ac8e4a58abad6eac8923b66ba5c1de39c4d5918edbde292d6", seq: "0" },
    proof: {
        owner: "3be8886cd97dda18071950e1156036be8afeae6ed159c2e5406fefaecfb38981088320cd26132452d48ff0cd450ea56b566315e424af8f1fd03cbceb85bcd9b4",
        active: "9849e856b2f114897b58c43cd7234b7dfc0e8b9d906f311fe7ac084e4d86612e20ff7fa27f7b6dbf79253d18460cf7f5b733ea58f20290023b2fd4bf8fb0f856",
    },
};
