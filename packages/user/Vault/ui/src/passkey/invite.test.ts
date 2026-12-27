import { describe, expect, it } from "vitest";

import { inviteAddress, inviteOrigin, readOutcome } from "./invite";

describe("a sign-up with an invite", () => {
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

    it("reads a list of checkers that could not be had as a code of its own, each of the two kinds: never as a refusal, whose sentence says to press again", () => {
        expect(readOutcome({ created: false, code: "network-cannot", detail: "this chain cannot check that type of key" })).toEqual({ created: false, code: "network-cannot" });
        expect(readOutcome({ created: false, code: "no-answer", detail: "the network did not say which code checks a key (503)" })).toEqual({ created: false, code: "no-answer" });
    });
});
