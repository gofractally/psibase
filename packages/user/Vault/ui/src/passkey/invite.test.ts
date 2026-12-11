import { describe, expect, it } from "vitest";

import { inviteAddress, inviteOrigin, readClaim, readOutcome } from "./invite";

describe("a sign-up with a gift invite", () => {
    it("speaks to the invite service of this network and nobody else", () => {
        expect(inviteOrigin("psibase.io", "https:")).toBe("https://invite.psibase.io");
        expect(inviteAddress("https://invite.psibase.io/i/8f3k2a", "psibase.io", "https:")?.pathname).toBe("/i/8f3k2a");
        for (const other of [
            null,
            "",
            "https://invite.psibase.io/",
            "https://invite.psibase.io/i/8F3K2A",
            "https://invite.psibase.io/i/8f3k2a?x=1",
            "https://invite.psibase.io/i/8f3k2a#secret",
            "http://invite.psibase.io/i/8f3k2a",
            "https://invite.psibase.io.evil.example/i/8f3k2a",
            "https://evil.psibase.io/i/8f3k2a",
            "https://user@invite.psibase.io/i/8f3k2a",
        ])
            expect(inviteAddress(other, "psibase.io", "https:")).toBeUndefined();
    });

    it("reads an answer as data", () => {
        expect(readOutcome({ created: true })).toEqual({ created: true });
        expect(readOutcome({ created: false, code: "name-taken" })).toEqual({ created: false, code: "name-taken" });
        expect(readOutcome({ created: "yes" })).toEqual({ created: false, code: "refused" });
        expect(readOutcome({ code: "<b>anything</b>" })).toEqual({ created: false, code: "refused" });
        expect(readOutcome(undefined)).toEqual({ created: false, code: "refused" });
    });

    it("signs a claim only for accept and then transfer", () => {
        const accept = { method: "accept", rawData: "0401000000" };
        const take = { method: "transfer", rawData: "1a00" };
        expect(readClaim({ actions: [accept, take] })).toEqual([accept, take]);
        expect(readClaim({ actions: [take, accept] })).toBeUndefined();
        expect(readClaim({ actions: [accept] })).toBeUndefined();
        expect(readClaim({ actions: [accept, take, take] })).toBeUndefined();
        expect(readClaim({ actions: [accept, { method: "transfer", rawData: "1A00" }] })).toBeUndefined();
        expect(readClaim({ actions: [accept, { method: "credit", rawData: "1a00" }] })).toBeUndefined();
        expect(readClaim({ actions: [accept, { ...take, sender: "alice", service: "other" }] })).toEqual([accept, take]);
        expect(readClaim(null)).toBeUndefined();
    });
});
