// The wallet's keys as the page asks them of the app's own client plugin (keys-plugin.ts): what crosses, and
// that what comes back is what the wallet had before (the same extended keys, so the same addresses).
import { secp256k1 } from "@noble/curves/secp256k1.js";
import { sha256 } from "@noble/hashes/sha2.js";
import { createBase58check, hex } from "@scure/base";
import { describe, expect, it } from "vitest";

import { accountFromXpub, accountPath } from "./bitcoin/accounts";
import { NETWORKS } from "./bitcoin/networks";
import { HARDENED } from "./keys";
import { createMockKeys } from "./keys-mock";
import { pluginKeys } from "./keys-plugin";

const b58 = createBase58check(sha256);
/** The published test hierarchy stands in for the vault: the plugin's answers are made from it, as bytes in hex. */
const vault = createMockKeys();
const plugin = () => {
    const calls: { method: string; args: Record<string, unknown> }[] = [];
    const call = async (method: string, args: Record<string, unknown>): Promise<unknown> => {
        calls.push({ method, args });
        switch (method) {
            case "wallet_xpub": {
                const key = args.key as { path: number[] };
                return hex.encode(b58.decode(await vault.xpub(key.path)));
            }
            case "wallet_sign": {
                const items = args.items as { kind: number; key: { path: number[]; tweak: string }; digest: string }[];
                const signed = await vault.sign(
                    items.map((i) =>
                        i.kind === 0
                            ? { kind: "ecdsa" as const, path: i.key.path, digest: hex.decode(i.digest) }
                            : { kind: "schnorr" as const, path: i.key.path, message: hex.decode(i.digest), tweak: i.key.tweak ? hex.decode(i.key.tweak) : undefined },
                    ),
                );
                return signed.map((s) => hex.encode(s));
            }
            default:
                throw new Error(`no such method: ${method}`);
        }
    };
    return { calls, keys: pluginKeys(call, () => "bitcoin") };
};

describe("the wallet's keys through the app's client plugin", () => {
    // FAULT CAUGHT: the 78 bytes are put into text wrongly (another version, no checksum, hex in place of the
    // standard form): the wallet derives no address, or other addresses than before.
    it("the extended key is the standard text of the bytes the plugin answered: the addresses are the ones the same hierarchy gave before", async () => {
        const p = plugin();
        const network = NETWORKS.testnet4;
        const path = accountPath("segwit", network);
        const xpub = await p.keys.xpub(path);
        expect(xpub).toBe(await vault.xpub(path));
        expect(accountFromXpub("segwit", network, xpub).address(0, 0).address).toBe(accountFromXpub("segwit", network, await vault.xpub(path)).address(0, 0).address);
        expect(p.calls).toEqual([{ method: "wallet_xpub", args: { key: { seed: "bitcoin", path, tweak: "" } } }]);
    });

    // FAULT CAUGHT: a request crosses changed (the taproot tweak dropped, the digest of another input, the kinds
    // swapped), or the signatures come back in another order: a payment that Bitcoin refuses.
    it("each request crosses as the wallet made it, and the signatures come back as bytes in the order asked", async () => {
        const p = plugin();
        const path = [(HARDENED | 84) >>> 0, (HARDENED | 1) >>> 0, HARDENED >>> 0, 0, 3];
        const [d1, d2] = [sha256(new Uint8Array([1])), sha256(new Uint8Array([2]))];
        const tweak = sha256(new Uint8Array([3]));
        const signatures = await p.keys.sign([
            { kind: "ecdsa", path, digest: d1 },
            { kind: "schnorr", path, message: d2, tweak },
            { kind: "ecdsa", path, digest: d2 },
        ]);
        expect(p.calls).toEqual([
            {
                method: "wallet_sign",
                args: {
                    items: [
                        { kind: 0, key: { seed: "bitcoin", path, tweak: "" }, digest: hex.encode(d1) },
                        { kind: 1, key: { seed: "bitcoin", path, tweak: hex.encode(tweak) }, digest: hex.encode(d2) },
                        { kind: 0, key: { seed: "bitcoin", path, tweak: "" }, digest: hex.encode(d2) },
                    ],
                },
            },
        ]);
        expect(signatures.map((s) => s instanceof Uint8Array && s.length)).toEqual([64, 64, 64]);
        const publicKey = hex.decode(hex.encode(b58.decode(await vault.xpub(path))).slice(-66));
        expect(secp256k1.verify(signatures[0], d1, publicKey, { prehash: false })).toBe(true);
        expect(secp256k1.verify(signatures[2], d2, publicKey, { prehash: false })).toBe(true);
        expect(secp256k1.verify(signatures[0], d2, publicKey, { prehash: false })).toBe(false);
    });

    // FAULT CAUGHT: an answer that is not one signature a request is used as far as it goes: an input left
    // unsigned, found only when Bitcoin refuses the payment.
    it("an answer with another number of signatures, or one that is not 64 bytes, is refused whole", async () => {
        const digest = sha256(new Uint8Array([1]));
        for (const answer of [[], ["cd".repeat(64), "cd".repeat(64)], ["cd".repeat(63)], "cd".repeat(64)])
            await expect(pluginKeys(async () => answer, () => "bitcoin").sign([{ kind: "ecdsa", path: [0], digest }])).rejects.toThrow(/signature/);
    });
});
