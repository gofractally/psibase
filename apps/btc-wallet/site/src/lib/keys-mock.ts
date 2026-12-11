// Keys for tests and demonstrations: the whole hierarchy of the published
// BIP39 test mnemonic, held in memory. Everyone knows this mnemonic, so
// nothing sent to its addresses is safe; the app shows a banner whenever
// these keys are in use.
import { schnorr, secp256k1 } from "@noble/curves/secp256k1.js";
import { pbkdf2 } from "@noble/hashes/pbkdf2.js";
import { sha512 } from "@noble/hashes/sha2.js";
import { HDKey } from "@scure/bip32";

import type { KeysStatus, SignRequest, WalletKeys } from "./keys";

export const MOCK_MNEMONIC =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

/** BIP39: the seed is PBKDF2-HMAC-SHA512 of the sentence, 2048 rounds. */
const seedFromMnemonic = (mnemonic: string, passphrase = "") =>
    pbkdf2(
        sha512,
        new TextEncoder().encode(mnemonic.normalize("NFKD")),
        new TextEncoder().encode(`mnemonic${passphrase}`.normalize("NFKD")),
        { c: 2048, dkLen: 64 },
    );

const N = secp256k1.CURVE.n;
const toBig = (b: Uint8Array) =>
    b.reduce((acc, byte) => (acc << 8n) | BigInt(byte), 0n);
const toBytes32 = (n: bigint) => {
    const out = new Uint8Array(32);
    for (let i = 31; i >= 0; i--, n >>= 8n) out[i] = Number(n & 0xffn);
    return out;
};

/**
 * BIP341's key tweak: the key is first negated if its point has odd Y (an
 * x-only key always means the even one), then the tweak is added.
 */
const tweakPrivateKey = (privateKey: Uint8Array, tweak: Uint8Array) => {
    const d = toBig(privateKey);
    const evenY = secp256k1.getPublicKey(privateKey, true)[0] === 2;
    const t = toBig(tweak);
    if (t >= N) throw new Error("Tweak out of range.");
    const out = ((evenY ? d : N - d) + t) % N;
    if (out === 0n) throw new Error("Tweaked key is zero.");
    return toBytes32(out);
};

export const createMockKeys = (mnemonic = MOCK_MNEMONIC): WalletKeys => {
    let master: HDKey | undefined;
    // Derived on first use: 2048 rounds is noticeable on a phone.
    const root = () => (master ??= HDKey.fromMasterSeed(seedFromMnemonic(mnemonic)));
    const node = (path: number[]) =>
        path.reduce((key, step) => key.deriveChild(step), root());
    const privateKey = (path: number[]) => {
        const key = node(path).privateKey;
        if (!key) throw new Error("No private key at this path.");
        return key;
    };

    return {
        async status(): Promise<KeysStatus> {
            return {
                account: "demo",
                unlocked: true,
                exists: true,
                unlockUrl: (returnTo) => returnTo,
            };
        },
        async xpub(path) {
            return node(path).publicExtendedKey;
        },
        async sign(requests: SignRequest[]) {
            return requests.map((r) => {
                const key = privateKey(r.path);
                if (r.kind === "ecdsa") {
                    if (r.digest.length !== 32)
                        throw new Error("An ECDSA digest is 32 bytes.");
                    return secp256k1
                        .sign(r.digest, key, { lowS: true, prehash: false })
                        .toBytes("compact");
                }
                if (r.message.length !== 32)
                    throw new Error("A Schnorr message is 32 bytes.");
                return schnorr.sign(
                    r.message,
                    r.tweak ? tweakPrivateKey(key, r.tweak) : key,
                );
            });
        },
    };
};

export const mockKeys: WalletKeys = createMockKeys();
