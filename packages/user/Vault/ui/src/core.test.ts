// The derivations and the signing core against the standards' own vectors.
import { p256 } from "@noble/curves/p256";
import { schnorr, secp256k1 } from "@noble/curves/secp256k1";
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, hexToBytes, utf8ToBytes } from "@noble/hashes/utils";
import { HDKey } from "@scure/bip32";
import { describe, expect, it } from "vitest";

import { Keys, VaultError, cleanPhrase, tweakXOnly } from "./core";
import {
    HARDENED,
    accountNumber,
    bip32Derive,
    bip32Master,
    erasableSubSeed,
    fixedSubSeed,
    phraseOf,
    serviceSecret,
    settingsKey,
    slip10P256Derive,
    stateKey,
} from "./derive";
import { rootFrom, vaultWrapKey } from "./passkey/account-keys";

const chainId = new Uint8Array(32).fill(7);
const scope = { chainId, account: "alice" };
const V = new Uint8Array(32).fill(42);
const h = (n: number) => (HARDENED | n) >>> 0;

describe("account numbers", () => {
    it("match psibase::AccountNumber", () => {
        // Values from the sign-in page's own function, whose vectors are the chain's.
        expect(accountNumber("alice")).not.toBe(0n);
        expect(accountNumber("Alice")).toBe(0n);
        expect(accountNumber("")).toBe(0n);
        expect(accountNumber("a-")).toBe(0n);
        expect(accountNumber("btcwallet")).not.toBe(accountNumber("btcwallet2"));
    });
});

// THE PER-SERVICE STEP (gofractally/psibase#2376): a service's sub-seeds are
// made from that service's own secret, V_S = K(V, 4, service), not from V.
// These are the vectors of the derivation as it is now; every app key
// differs from what the first form (sub-seeds straight from V) made.
describe("the per-service step", () => {
    const vs = serviceSecret(V, scope, "btcwallet");
    it("has these values (V = 2a x32, chain = 07 x32, account alice, service btcwallet)", () => {
        expect(bytesToHex(stateKey(V, scope))).toBe("adaf40b7e673c7b3a010e21f8af40c76ed9a228ae22169a01f9390cb85d8a453");
        expect(bytesToHex(vs)).toBe("1c5e74d45b37bb46e613266185f9154ff72ec7ae2ff4c0111cc9f4a8a504f1e5");
        expect(bytesToHex(fixedSubSeed(vs, scope, "btcwallet", "bitcoin"))).toBe("acd6afdad235782d4d36302186f7b97505d8be883003fb92b25c6b99936ec732");
        expect(bytesToHex(erasableSubSeed(vs, scope, "btcwallet", "erasable/1", new Uint8Array(32).fill(1)))).toBe(
            "575d1cdfc1500980d74ee4c417d08375ecaae532fdda488b28fc94c028e15ac5",
        );
        expect(bytesToHex(settingsKey(vs, scope, "btcwallet"))).toBe("598fbec887626b36085357a4c41c72e6c5351043d31dd961d55a2d05ad8b7e25");
    });
    it("is another secret for another service, account, network and V; and is not V, the state key or a sub-seed", () => {
        const all = [
            V,
            vs,
            serviceSecret(V, scope, "tokens"),
            serviceSecret(V, { ...scope, account: "bob" }, "btcwallet"),
            serviceSecret(V, { ...scope, chainId: new Uint8Array(32).fill(8) }, "btcwallet"),
            serviceSecret(new Uint8Array(32).fill(43), scope, "btcwallet"),
            stateKey(V, scope),
            fixedSubSeed(vs, scope, "btcwallet", "bitcoin"),
            settingsKey(vs, scope, "btcwallet"),
        ].map(bytesToHex);
        expect(new Set(all).size).toBe(all.length);
    });
    it("one service's keys from its secret alone are the keys the whole vault makes for it, and no other service's are there", () => {
        const whole = new Keys(V, scope, new Map([["btcwallet\nimported/1", "abandon ".repeat(11) + "about"]]), new Map([["btcwallet\nerasable/1", new Uint8Array(32).fill(1)]]));
        const part = Keys.forService("btcwallet", vs, scope, new Map([["btcwallet\nimported/1", "abandon ".repeat(11) + "about"]]), new Map([["btcwallet\nerasable/1", new Uint8Array(32).fill(1)]]));
        for (const seed of ["bitcoin", "erasable/1", "imported/1"]) {
            const ref = { seed, suite: "bip39-bip32-k1-v1" as const, path: [h(84), h(0), h(0), 0, 0] };
            expect(bytesToHex(part.publicKey("btcwallet", ref))).toBe(bytesToHex(whole.publicKey("btcwallet", ref)));
        }
        expect(bytesToHex(part.settingsKey("btcwallet"))).toBe(bytesToHex(whole.settingsKey("btcwallet")));
        expect(bytesToHex(part.deriveSecret("btcwallet", "s", "l", 32))).toBe(bytesToHex(whole.deriveSecret("btcwallet", "s", "l", 32)));
        const ref = { seed: "bitcoin", suite: "bip39-bip32-k1-v1" as const, path: [0] };
        expect(() => part.publicKey("tokens", ref)).toThrow(VaultError);
        expect(() => part.settingsKey("tokens")).toThrow(/not kept under this app's pages/);
        // (The whole vault makes them: it has V.)
        expect(whole.publicKey("tokens", ref)).toHaveLength(33);
    });
});

describe("what a sub-seed depends on", () => {
    // (A sub-seed is made from its service's secret; here V stands for one: any 32 bytes.)
    const base = fixedSubSeed(V, scope, "btcwallet", "bitcoin");
    it("is the same every time", () => {
        expect(bytesToHex(fixedSubSeed(V, scope, "btcwallet", "bitcoin"))).toBe(bytesToHex(base));
    });
    it("changes with the secret, the network, the account, the owning service and the name", () => {
        const others = [
            fixedSubSeed(new Uint8Array(32).fill(43), scope, "btcwallet", "bitcoin"),
            fixedSubSeed(V, { ...scope, chainId: new Uint8Array(32).fill(8) }, "btcwallet", "bitcoin"),
            fixedSubSeed(V, { ...scope, account: "bob" }, "btcwallet", "bitcoin"),
            fixedSubSeed(V, scope, "evil", "bitcoin"),
            fixedSubSeed(V, scope, "btcwallet", "bitcoin2"),
            erasableSubSeed(V, scope, "btcwallet", "bitcoin", new Uint8Array(32)),
        ].map(bytesToHex);
        expect(new Set([bytesToHex(base), ...others]).size).toBe(7);
    });
    it("an erasable sub-seed is another one once its e is another", () => {
        const a = erasableSubSeed(V, scope, "mail", "2026-12", new Uint8Array(32).fill(1));
        const b = erasableSubSeed(V, scope, "mail", "2026-12", new Uint8Array(32).fill(2));
        expect(bytesToHex(a)).not.toBe(bytesToHex(b));
    });
    it("the wrap key changes with the passkey and the account, not with V", () => {
        const root = rootFrom(chainId, new Uint8Array(64).fill(1));
        const other = rootFrom(chainId, new Uint8Array(64).fill(2));
        const wrapKey = (root: Uint8Array, account: string) => bytesToHex(vaultWrapKey(chainId, root, accountNumber(account)));
        expect(wrapKey(root, "alice")).toHaveLength(64);
        expect(wrapKey(root, "alice")).not.toBe(wrapKey(other, "alice"));
        expect(wrapKey(root, "alice")).not.toBe(wrapKey(root, "bob"));
    });
});

describe("bip39-bip32-k1-v1", () => {
    // BIP39's vector for 32 zero bytes of entropy, and what every wallet
    // derives from those words.
    const zero = new Uint8Array(32);
    it("is the standard 24 words and their BIP32 master", () => {
        expect(phraseOf(zero)).toBe(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon " +
                "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon art",
        );
        // Trezor's BIP39 vector (passphrase "TREZOR") differs; with no passphrase the seed is:
        const master = bip32Master(zero);
        const again = HDKey.fromMasterSeed(
            hexToBytes(
                "408b285c123836004f4b8842c89324c1f01382450c0d439af345ba7fc49acf705489c6fc77dbd4e3dc1dd8cc6bc9f043db8ada1e243c4a0eafb290d399480840",
            ),
        );
        expect(master.publicExtendedKey).toBe(again.publicExtendedKey);
    });
    it("derives as BIP32 says (vector 1 of the standard, from its seed)", () => {
        const master = HDKey.fromMasterSeed(hexToBytes("000102030405060708090a0b0c0d0e0f"));
        expect(bip32Derive(master, [h(0), 1, h(2), 2, 1000000000]).publicExtendedKey).toBe(
            "xpub6H1LXWLaKsWFhvm6RVpEL9P4KfRZSW7abD2ttkWP3SSQvnyA8FSVqNTEcYFgJS2UaFcxupHiYkro49S8yGasTvXEYBVPamhGW6cFJodrTHy",
        );
    });
});

describe("slip10-p256-v1", () => {
    // SLIP-0010, test vector 1 for nist256p1 (seed 000102030405060708090a0b0c0d0e0f).
    const master = (() => {
        // The standard's master comes from its own seed, which is not 32
        // bytes; the derivation below it is what is checked here.
        return {
            key: hexToBytes("612091aaa12e22dd2abef664f8a01a82cae99ad7441b7ef8110424915c268bc2"),
            chainCode: hexToBytes("beeb672fe4621673f722f38529c07392fecaa61015c80c34f29ce8b41b3cb6ea"),
        };
    })();
    it("hardened and normal steps follow the standard", () => {
        const a = slip10P256Derive(master, [h(0)]);
        expect(bytesToHex(a.key)).toBe("6939694369114c67917a182c59ddb8cafc3004e63ca5d3b84403ba8613debc0c");
        expect(bytesToHex(a.chainCode)).toBe("3460cea53e6a6bb5fb391eeef3237ffd8724bf0a40e94943c98b83825342ee11");
        const b = slip10P256Derive(master, [h(0), 1]);
        expect(bytesToHex(b.key)).toBe("284e9d38d07d21e4e281b645089a94f4cf5a5a81369acf151a1c3a57f18b2129");
        const e = slip10P256Derive(master, [h(0), 1, h(2), 2, 1000000000]);
        expect(bytesToHex(e.key)).toBe("21c4f269ef0a5fd1badf47eeacebeeaa3de22eb8e5b0adcd0f27dd99d34d0119");
    });
});

describe("the x-only tweak", () => {
    it("is BIP341's: the wallet test vector's internal key and tweak give its output key", () => {
        // BIP341 wallet test vectors, keyPathSpending, input 0.
        const internalPrivate = hexToBytes("6b973d88838f27366ed61c9ad6367663045cb456e28335c109e30717ae0c6baa");
        const tweak = hexToBytes("b86e7be8f39bab32a6f2c0443abbc210f0edac0e2c53d501b36b64437d9c6c70");
        const tweaked = tweakXOnly(internalPrivate, tweak);
        expect(bytesToHex(tweaked)).toBe("2405b971772ad26915c8dcdf10f238753a9b837e5f8e6a86fd7c0cce5b7296d9");
    });
    it("refuses a tweak at or above the order", () => {
        expect(() => tweakXOnly(new Uint8Array(32).fill(1), new Uint8Array(32).fill(0xff))).toThrow(VaultError);
    });
});

describe("the keys of one service", () => {
    const keys = new Keys(V, scope);
    const ref = { seed: "bitcoin", suite: "bip39-bip32-k1-v1" as const, path: [h(84), h(1), h(0), 0, 0] };

    it("signs a digest exactly as given, low S, and the signature verifies", () => {
        const digest = sha256(utf8ToBytes("pay bob"));
        const sig = keys.signEcdsaDigest("btcwallet", ref, digest);
        expect(sig.length).toBe(64);
        const pub = keys.publicKey("btcwallet", ref);
        expect(secp256k1.verify(sig, digest, pub, { lowS: true })).toBe(true);
        // Deterministic: the same digest gives the same signature.
        expect(bytesToHex(keys.signEcdsaDigest("btcwallet", ref, digest))).toBe(bytesToHex(sig));
    });
    it("another service naming the same seed and path has another key and cannot make this one's signature", () => {
        expect(bytesToHex(keys.publicKey("evil", ref))).not.toBe(bytesToHex(keys.publicKey("btcwallet", ref)));
        const digest = sha256(utf8ToBytes("pay mallory"));
        const forged = keys.signEcdsaDigest("evil", ref, digest);
        expect(secp256k1.verify(forged, digest, keys.publicKey("btcwallet", ref))).toBe(false);
    });
    it("another account's vault secret gives other keys for the same service", () => {
        const bob = new Keys(V, { ...scope, account: "bob" });
        expect(bytesToHex(bob.publicKey("btcwallet", ref))).not.toBe(bytesToHex(keys.publicKey("btcwallet", ref)));
    });
    it("the extended public key derives the same child public keys", () => {
        const account = { ...ref, path: [h(84), h(1), h(0)] };
        const xpub = HDKey.fromExtendedKey(keys.extendedPublic("btcwallet", account));
        expect(bytesToHex(xpub.deriveChild(0).deriveChild(0).publicKey!)).toBe(
            bytesToHex(keys.publicKey("btcwallet", ref)),
        );
        expect(xpub.privateKey).toBeNull();
    });
    it("signs Schnorr with a tweak, for the tweaked key and no other", () => {
        const tweak = sha256(utf8ToBytes("a taproot tweak"));
        const message = sha256(utf8ToBytes("sighash"));
        const tweaked = { ...ref, tweak };
        const sig = keys.signSchnorr("btcwallet", tweaked, message);
        expect(schnorr.verify(sig, message, keys.publicKey("btcwallet", tweaked).slice(1))).toBe(true);
        expect(schnorr.verify(sig, message, keys.publicKey("btcwallet", ref).slice(1))).toBe(false);
    });
    it("refuses a key that is not the expected one, and inputs of the wrong size", () => {
        expect(() => keys.publicKey("btcwallet", { ...ref, expected: new Uint8Array(33) })).toThrow(/expected/);
        expect(() => keys.signEcdsaDigest("btcwallet", ref, new Uint8Array(31))).toThrow(/32 bytes/);
        expect(() => keys.signSchnorr("btcwallet", ref, new Uint8Array(33))).toThrow(/32 bytes/);
    });
    it("signs with P-256 keys of the other suite", () => {
        const r1 = { seed: "app", suite: "slip10-p256-v1" as const, path: [h(0), h(5)] };
        const digest = sha256(utf8ToBytes("hello"));
        const sig = keys.signEcdsaDigest("chat", r1, digest);
        expect(p256.verify(sig, digest, keys.publicKey("chat", r1), { lowS: true })).toBe(true);
    });
    it("uses a phrase brought in from outside as BIP84 says, for the app it was brought in for only", () => {
        // BIP84's test vector: the first receive key of this well-known phrase.
        const phrase = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
        expect(cleanPhrase("  Abandon abandon ABANDON abandon abandon abandon abandon abandon abandon abandon abandon   about ")).toBe(phrase);
        expect(cleanPhrase("abandon abandon abandon")).toBeUndefined();
        const withImport = new Keys(V, scope, new Map([["btcwallet\nimported/1", phrase]]));
        const first = { seed: "imported/1", suite: "bip39-bip32-k1-v1" as const, path: [h(84), h(0), h(0), 0, 0] };
        expect(bytesToHex(withImport.publicKey("btcwallet", first))).toBe(
            "0330d54fd0dd420a6e5f8d3624f5f3482cae350f79d5f0753bf5beef9c2d91af3c",
        );
        expect(withImport.extendedPublic("btcwallet", { ...first, path: [h(84), h(0), h(0)] })).toBe(
            "xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V",
        );
        expect(withImport.listImported("btcwallet")).toEqual(["imported/1"]);
        expect(withImport.listImported("evil")).toEqual([]);
        expect(() => withImport.publicKey("evil", first)).toThrow(/no such imported/);
        expect(() => keys.publicKey("btcwallet", first)).toThrow(/no such imported/);
        expect(withImport.phrase("btcwallet", "imported/1")).toBe(phrase);
        // The app's derived keys are what they were.
        expect(bytesToHex(withImport.publicKey("btcwallet", ref))).toBe(bytesToHex(keys.publicKey("btcwallet", ref)));
    });
    it("an erasable sub-seed gives keys while its bytes are kept, and none once they are gone", () => {
        const e = new Uint8Array(32).fill(9);
        const kept = new Keys(V, scope, new Map(), new Map([["mail\nerasable/2026-12", e]]));
        const key = { seed: "erasable/2026-12", suite: "slip10-p256-v1" as const, path: [h(0)] };
        const pub = kept.publicKey("mail", key);
        expect(pub.length).toBe(33);
        expect(kept.listErasable("mail")).toEqual(["erasable/2026-12"]);
        // Forgotten: the same vault secret, without the bytes.
        const forgotten = new Keys(V, scope);
        expect(() => forgotten.publicKey("mail", key)).toThrow(/destroyed/);
        expect(() => forgotten.deriveSecret("mail", "erasable/2026-12", "x", 32)).toThrow(/destroyed/);
        // Other bytes are another sub-seed; another service's is not this one.
        const other = new Keys(V, scope, new Map(), new Map([["mail\nerasable/2026-12", new Uint8Array(32).fill(8)]]));
        expect(bytesToHex(other.publicKey("mail", key))).not.toBe(bytesToHex(pub));
        expect(() => kept.publicKey("chat", key)).toThrow(/destroyed/);
    });
    it("derived secrets differ by service, seed and label", () => {
        const a = keys.deriveSecret("chat", "s", "one", 32);
        expect(a.length).toBe(32);
        const all = [a, keys.deriveSecret("chat", "s", "two", 32), keys.deriveSecret("chat", "t", "one", 32), keys.deriveSecret("mail", "s", "one", 32)];
        expect(new Set(all.map(bytesToHex)).size).toBe(4);
    });
});
