import { beforeEach, describe, expect, it } from "vitest";

import { keepSequence, keptSequence, raiseSequence } from "./sequence-kept";

describe("the last sequence this browser signed for an account", () => {
    beforeEach(() => localStorage.clear());

    it("is kept for the account, and none is kept for another", () => {
        expect(keptSequence("alice")).toBeNull();
        keepSequence("alice", 1_800_000_000);
        expect([keptSequence("alice"), keptSequence("bob")]).toEqual([1_800_000_000, null]);
    });

    it("WHAT WAS SIGNED IS WHAT IS KEPT, also below what was kept; what the chain says only raises it", () => {
        keepSequence("alice", 1_800_003_601);
        keepSequence("alice", 1_800_000_000);
        expect(keptSequence("alice")).toBe(1_800_000_000);
        raiseSequence("alice", 1_799_999_999);
        expect(keptSequence("alice")).toBe(1_800_000_000);
        raiseSequence("alice", 1_800_000_030);
        expect(keptSequence("alice")).toBe(1_800_000_030);
        raiseSequence("bob", 7);
        expect(keptSequence("bob")).toBe(7);
    });

    it("what is stored and is no sequence (no number, a fraction, 0 or less, more than 32 bits hold) is none kept", () => {
        for (const stored of ["abc", "1.5", "0", "-3", "4294967296", ""]) {
            localStorage.setItem("host:tx-sequence:alice", stored);
            expect(keptSequence("alice")).toBeNull();
        }
        localStorage.setItem("host:tx-sequence:alice", "4294967295");
        expect(keptSequence("alice")).toBe(4_294_967_295);
    });
});
