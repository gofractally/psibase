// SIGNING A TERMINAL IN AS AN ACCOUNT THAT IS OPENED WITH ITS SECRET KEY (gofractally/psibase#3314): the page reads
// what the record of the account's vault says opened it (as the vault keeps it: ../store.ts), asks for the key at
// once where it says key, names no passkey to the device for such an account, and hands the terminal the very bytes
// a passkey of the same account would have handed it (handed.ts).
//
// The store is the real one over a stand-in for the browser's database; the keys are made by the real functions.
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { accountNumber } from "../derive";
import { fakeDatabase } from "../fake-database";
import { rootFrom, seedOf, vaultSecretOf, vaultWrapKey } from "../passkey/account-keys";
import { namedPasskey } from "../passkey/named-passkey";
import { exportedSecretKey, inPlaceOfPasskey, secretKeyOf } from "../passkey/secret-key";
import { openVault } from "../vault.testkit";
import { secretForTerminal } from "./terminal-secret";
import { wayPressed } from "./ways";

const CHAIN = new Uint8Array(32).fill(7);

let session: typeof import("../session");
let store: typeof import("../store");
let passkey: typeof import("../passkey/passkey");
let handed: typeof import("./handed");
beforeEach(async () => {
    vi.resetModules();
    vi.stubGlobal("indexedDB", fakeDatabase());
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(CHAIN))));
    session = await import("../session");
    store = await import("../store");
    passkey = await import("../passkey/passkey");
    handed = await import("./handed");
});
afterEach(() => vi.unstubAllGlobals());

/**
 * A vault of `account` here, made by the account's secret key (`byKey`) or by a passkey, either found to be the
 * account's, under the id `credentialId`.
 */
const vaultOf = async (account: string, byKey: boolean, credentialId: Uint8Array) => {
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(0x11));
    const n = accountNumber(account);
    await openVault(session, store, account, vaultWrapKey(CHAIN, root, n), credentialId, { derived: vaultSecretOf(CHAIN, root, n), byKey, foundOwn: true });
    return (await store.load(`${bytesToHex(CHAIN)}:${account}`))!;
};
const ID = new Uint8Array(16).fill(0x5c);

describe("which of the two the page's button asks for, by the vault's record as it is kept", () => {
    it("A VAULT OPENED WITH THE ACCOUNT'S SECRET KEY: the key, at once", async () => {
        expect(wayPressed(store.opensByKey(await vaultOf("kay", true, ID)), "button")).toBe("key");
    });
    it("and on the way round (the small link) no passkey is named to the device: the vault's id only stands in for one", async () => {
        expect(namedPasskey(await vaultOf("kay", true, ID), wayPressed(true, "link"))).toBeUndefined();
    });
    it("A VAULT OPENED WITH A PASSKEY: the passkey, as before", async () => {
        expect(wayPressed(store.opensByKey(await vaultOf("pat", false, ID)), "button")).toBe("passkey");
    });
    it("and it is asked for by its id, as before", async () => {
        expect(namedPasskey(await vaultOf("pat", false, ID), wayPressed(false, "button"))).toEqual(ID);
    });
});

describe("WHAT THE TERMINAL IS HANDED IS THE SAME ON BOTH WAYS (handed.ts)", () => {
    const EXPIRES = 1_800_000_000;
    const hand = (unlocked: import("../passkey/passkey").Unlocked) => handed.handedOver(unlocked, "kay", { owner: 0n, active: 0n }, bytesToHex(CHAIN), EXPIRES, secretForTerminal);
    /** A passkey's answer, as a device gives one: 32 bytes. */
    const answer = () => new Uint8Array(32).fill(0x22);
    /** A passkey's use, as the page has it once the device answered. */
    const byPasskey = () => passkey.unlockWith({ credentialId: new Uint8Array(32).fill(0x5c), secret: answer(), secretIs: "answer", userId: new Uint8Array(8).fill(1) });
    /** The same account's secret key (this network's seed of that passkey's answer, as a secret key is written: 52 characters), typed in the passkey's place. */
    const byTypedKey = async () => passkey.unlockWith(inPlaceOfPasskey(secretKeyOf(exportedSecretKey(seedOf(CHAIN, answer())))!));

    it("the account's secret key, typed, hands over the very bytes its passkey hands over: the signing key and the account's secret", async () => {
        expect(hand(await byTypedKey())).toEqual(hand(await byPasskey()));
    });
    it("and they are that key's own: another key hands another signing key and another secret", async () => {
        const mine = hand(await byTypedKey()).handOff;
        const other = hand(await passkey.unlockWith(inPlaceOfPasskey(new Uint8Array(32).fill(0x33)))).handOff;
        expect([other.privateKey === mine.privateKey, other.secret === mine.secret]).toEqual([false, false]);
    });
    it("the secret in it is the account's own on this network, as the page writes it out, and nothing wider than that", async () => {
        const { chainId, root } = await byTypedKey();
        expect(hand(await byTypedKey()).handOff.secret).toBe(secretForTerminal(vaultSecretOf(chainId, root, accountNumber("kay"))));
    });
    it("the record names the network and the account, and runs out when the page says", async () => {
        const { chain, account, expires } = hand(await byTypedKey()).handOff;
        expect({ chain, account, expires }).toEqual({ chain: bytesToHex(CHAIN), account: "kay", expires: EXPIRES });
    });
});
