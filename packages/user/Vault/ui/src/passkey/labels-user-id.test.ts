import { describe, expect, it } from "vitest";

import { accountOfUserId, toB64Url, userIdFor } from "./labels";

const CHAIN = "00000002e6f59c720aa59533677bb8b1c0ffee00c0ffee00c0ffee00c0ffee00";
const OTHER = "11111111e6f59c720aa59533677bb8b1c0ffee00c0ffee00c0ffee00c0ffee00";
const text = (bytes: Uint8Array) => new TextDecoder().decode(bytes);

describe("the account a passkey says it is for", () => {
    it("is the account's name and the start of the chain's id", () => {
        const id = userIdFor("alice", CHAIN);
        expect(text(id)).toBe("alice@00000002e6f59c720aa59533677bb8b1");
        expect(id.length).toBeLessThanOrEqual(64);
        expect(accountOfUserId(id, CHAIN)).toEqual({ account: "alice", here: true, own: true });
    });
    it("is read back from the form a used passkey gives it in", () => {
        expect(accountOfUserId(toB64Url(userIdFor("bob-2", CHAIN)), CHAIN)).toEqual({
            account: "bob-2",
            here: true,
            own: true,
        });
    });
    it("says when the passkey is for another chain", () => {
        expect(accountOfUserId(userIdFor("alice", OTHER), CHAIN)).toEqual({
            account: "alice",
            here: false,
            own: true,
        });
    });
    it("is the same for every passkey of a name, except one made to take the account over", () => {
        expect(text(userIdFor("alice", CHAIN))).toBe(text(userIdFor("alice", CHAIN)));
        const fresh = userIdFor("alice", CHAIN, true);
        expect(text(fresh)).not.toBe(text(userIdFor("alice", CHAIN)));
        expect(text(fresh)).not.toBe(text(userIdFor("alice", CHAIN, true)));
        expect(fresh.length).toBeLessThanOrEqual(64);
        // It still says whose it is.
        // Made to take the account over, not at sign-up: it may be waiting
        // for the account's keys, so it is never taken for a dead one.
        expect(accountOfUserId(fresh, CHAIN)).toEqual({ account: "alice", here: true, own: false });
    });
    it("fits the longest name", () => {
        const account = "a".repeat(24);
        const id = userIdFor(account, CHAIN, true);
        expect(id.length).toBe(64);
        expect(accountOfUserId(id, CHAIN)).toEqual({ account, here: true, own: false });
    });
    it("is nothing for a passkey made before passkeys said so, or for none", () => {
        expect(accountOfUserId(new Uint8Array(16).fill(7), CHAIN)).toBeUndefined();
        expect(accountOfUserId(undefined, CHAIN)).toBeUndefined();
        expect(accountOfUserId("not base64url!", CHAIN)).toBeUndefined();
        expect(accountOfUserId(new TextEncoder().encode("Alice@" + CHAIN.slice(0, 32)), CHAIN)).toBeUndefined();
    });
});
