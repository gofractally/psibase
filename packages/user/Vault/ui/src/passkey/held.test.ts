// What a passkey unlocked, kept by the vault between pages (held.ts): what is worked out from it later is what the
// passkey itself gives. The hand-over reads an account's public keys from what the passkey unlocked WHEN IT WAS MADE,
// and the person signs in afterwards by USING the passkey: the two must be one pair of keys.
import { describe, expect, it } from "vitest";

import { accountNumber, activeSecret, guestSecret, ownerSecret, publicKeyHex, rootFrom } from "./account-keys";
import { openHeld, sealHeld } from "./held";
import type { Unlocked } from "./passkey";

const CHAIN = new Uint8Array(32).fill(7);
const HANDLE = "ab".repeat(24);
/** The secret of the hold it is kept under, as the host's cookies keep one (../enter/epoch.ts): its cookie's id, and its 32 bytes. */
const SECRET = { id: "AAAAAAAAAAA", value: new Uint8Array(32).fill(9) };

/** What a use of the passkey whose secret is `prf` unlocks: as `unlockWith` makes it from the device's answer. */
const unlockedBy = (prf: Uint8Array): Unlocked => {
    const root = rootFrom(CHAIN, prf);
    const secret = guestSecret(CHAIN, root);
    return { chainId: CHAIN.slice(), root, guest: { publicKey: publicKeyHex(secret), secret }, credentialId: "Y3JlZA", userId: "cHJvZA", wipe: () => undefined };
};
/** The account's two public keys at 0/0 under what was unlocked: what the vault answers `pk/account-keys` with. */
const keysOf = (kept: Pick<Unlocked, "chainId" | "root">, account: string) => {
    const n = accountNumber(account);
    const owner = ownerSecret(kept.chainId, kept.root, n, 0n);
    return { owner: publicKeyHex(owner), active: publicKeyHex(activeSecret(kept.chainId, kept.root, n, 0n, 0n)) };
};

describe("what a passkey unlocked, kept and opened again", () => {
    it("gives the account the same two public keys as a later use of the same passkey does", async () => {
        const prf = new Uint8Array(64).fill(0x5a);
        // (At the making: kept under its handle. It may be wiped by whoever made it: what is kept is its own copy.)
        const made = unlockedBy(prf);
        const held = await sealHeld(made, { made: undefined }, HANDLE, Date.now() + 60_000, SECRET);
        made.root.fill(0);
        const kept = (await openHeld(held, HANDLE, SECRET.value))!;
        // (Later: the passkey is used again, and gives the same secret.)
        const used = unlockedBy(prf);
        expect(keysOf(kept, "prod")).toEqual(keysOf(used, "prod"));
        expect(kept.guest.publicKey).toBe(used.guest.publicKey);
        expect([kept.credentialId, kept.userId]).toEqual(["Y3JlZA", "cHJvZA"]);
        // (They are the account's own: another account's are other keys, and another passkey's are other keys.)
        expect(keysOf(kept, "prod")).not.toEqual(keysOf(kept, "alice"));
        expect(keysOf(kept, "prod")).not.toEqual(keysOf(unlockedBy(new Uint8Array(64).fill(0x5b)), "prod"));
    });

    it("is opened only under the handle it was kept under", async () => {
        const held = await sealHeld(unlockedBy(new Uint8Array(64).fill(1)), {}, HANDLE, Date.now() + 60_000, SECRET);
        expect(await openHeld(held, "cd".repeat(24), SECRET.value)).toBeUndefined();
        expect((await openHeld(held, HANDLE, SECRET.value))?.credentialId).toBe("Y3JlZA");
    });

    it("is opened only WITH THE SECRET OF ITS HOLD (gofractally/psibase#3451): with any other 32 bytes, one bit apart or all zero, nothing; and the record names its secret by its id", async () => {
        const held = await sealHeld(unlockedBy(new Uint8Array(64).fill(1)), {}, HANDLE, Date.now() + 60_000, SECRET);
        const oneBitApart = SECRET.value.slice();
        oneBitApart[31] ^= 1;
        expect({
            oneBitApart: (await openHeld(held, HANDLE, oneBitApart))?.credentialId,
            allZero: (await openHeld(held, HANDLE, new Uint8Array(32)))?.credentialId,
            itsOwn: (await openHeld(held, HANDLE, SECRET.value))?.credentialId,
            named: held.secret,
        }).toEqual({ oneBitApart: undefined, allZero: undefined, itsOwn: "Y3JlZA", named: SECRET.id });
    });
});
