// Whose a passkey is, where this browser has no vault of the account to test it against (whose.ts).
import { describe, expect, it } from "vitest";

import { accountNumber, activeSecret, bytesToHex, ownerSecret, publicKeyHex, publicKeyPem } from "./account-keys";
import { userIdFor } from "./labels";
import { mayTakeHeld, whoseIs } from "./whose";

const CHAIN = new Uint8Array(32).fill(7);
const rootOf = (n: number) => new Uint8Array(64).fill(n);

/** The record a chain has of `account` once its keys are the ones the passkey with `root` makes at these numbers. */
const chainWith = (root: Uint8Array, account: string, ownerSeq: bigint, activeSeq: bigint) => {
    const n = accountNumber(account);
    const owner = ownerSecret(CHAIN, root, n, ownerSeq);
    return {
        owner: { key: publicKeyHex(owner), seq: ownerSeq },
        active: { key: publicKeyHex(activeSecret(CHAIN, root, n, ownerSeq, activeSeq)), seq: activeSeq },
    };
};

const passkey = (root: Uint8Array, label: string | undefined) => ({
    chainId: CHAIN,
    root,
    ...(label ? { userId: userIdFor(label, bytesToHex(CHAIN)) } : {}),
});

describe("whose a passkey is where no vault of the account is kept here", () => {
    it("a passkey made for another name that derives the account's key on the chain is the account's", () => {
        // (An account handed over: `prod`'s keys were set to what alice's own passkey makes for `prod`.)
        const chain = chainWith(rootOf(1), "prod", 3n, 5n);
        expect(whoseIs(passkey(rootOf(1), "alice"), "prod", chain)).toEqual({ its: true, by: "key" });
        // (The chain writes the key as PEM as well: the same key.)
        expect(whoseIs(passkey(rootOf(1), "alice"), "prod", { ...chain, active: { ...chain.active, key: publicKeyPem(chain.active.key) } })).toEqual({ its: true, by: "key" });
        // (At whatever numbers the chain has now: the keys were replaced since, and the passkey makes those too.)
        expect(whoseIs(passkey(rootOf(1), "alice"), "prod", chainWith(rootOf(1), "prod", 4n, 9n))).toEqual({ its: true, by: "key" });
        // (And one that says nothing of itself.)
        expect(whoseIs(passkey(rootOf(1), undefined), "prod", chain)).toEqual({ its: true, by: "key" });
    });

    it("a passkey whose key the chain does not have is not the account's, whatever it says", () => {
        const chain = chainWith(rootOf(1), "prod", 3n, 5n);
        // Another passkey that SAYS it is prod's.
        expect(whoseIs(passkey(rootOf(2), "prod"), "prod", chain)).toEqual({ its: false, why: "key", says: "prod" });
        // Another passkey, another name: refused for the key, and described by its name.
        expect(whoseIs(passkey(rootOf(2), "alice"), "prod", chain)).toEqual({ its: false, why: "key", says: "alice" });
        // The right passkey, but the chain's active key was replaced since (another sequence number's key).
        const moved = { ...chain, active: { key: chainWith(rootOf(1), "prod", 3n, 6n).active.key, seq: 5n } };
        expect(whoseIs(passkey(rootOf(1), "prod"), "prod", moved)).toEqual({ its: false, why: "key", says: "prod" });
        // The key is the one made for THIS account: what the passkey makes for another account is not it.
        expect(whoseIs(passkey(rootOf(1), "prod"), "prod", chainWith(rootOf(1), "other", 3n, 5n))).toEqual({ its: false, why: "key", says: "prod" });
        // A key that cannot be read is no match.
        expect(whoseIs(passkey(rootOf(1), "prod"), "prod", { ...chain, active: { key: "zz", seq: 5n } })).toEqual({ its: false, why: "key", says: "prod" });
    });

    it("where the chain could not be asked, a passkey that does not say the account is refused, and one that does is taken", () => {
        expect(whoseIs(passkey(rootOf(1), "alice"), "prod", undefined)).toEqual({ its: false, why: "label", says: "alice" });
        expect(whoseIs(passkey(rootOf(1), undefined), "prod", undefined)).toEqual({ its: false, why: "label" });
        expect(whoseIs(passkey(rootOf(1), "prod"), "prod", undefined)).toEqual({ its: true, by: "label" });
    });
});

describe("whether a passkey passes the test a secret held from the vault's backup file is taken under (the vault's own unlock)", () => {
    // (prod's keys on the chain are another passkey's, or the node's own: not what rootOf(1) makes.)
    const others = chainWith(rootOf(9), "prod", 0n, 0n);

    it("is passed by a passkey that says the account though the chain's key is not one it makes", () => {
        expect(mayTakeHeld(passkey(rootOf(1), "prod"), "prod", others)).toBe(true);
    });

    it("is passed by a passkey that makes the chain's key though it says another name, or nothing", () => {
        const chain = chainWith(rootOf(1), "prod", 3n, 5n);
        expect(mayTakeHeld(passkey(rootOf(1), "alice"), "prod", chain)).toBe(true);
        expect(mayTakeHeld(passkey(rootOf(1), undefined), "prod", chain)).toBe(true);
    });

    it("is refused where the passkey neither makes the chain's key nor says the account", () => {
        expect(mayTakeHeld(passkey(rootOf(1), "alice"), "prod", others)).toBe(false);
        expect(mayTakeHeld(passkey(rootOf(1), undefined), "prod", others)).toBe(false);
    });

    it("goes by what the passkey says where the chain could not be asked", () => {
        expect(mayTakeHeld(passkey(rootOf(1), "prod"), "prod", undefined)).toBe(true);
        expect(mayTakeHeld(passkey(rootOf(1), "alice"), "prod", undefined)).toBe(false);
        expect(mayTakeHeld(passkey(rootOf(1), undefined), "prod", undefined)).toBe(false);
    });
});
