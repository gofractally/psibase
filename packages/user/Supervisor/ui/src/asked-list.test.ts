// The note that an app's own page asked for a switch (asked-list.ts): what
// lets the switching page skip its question for an app with "Don't ask again".
import { beforeEach, describe, expect, it } from "vitest";

import { askedIn, noteAsked, takeAsked } from "./asked-list";

const N = "0123456789abcdef01234567";
const N2 = "fedcba9876543210fedcba98";

describe("the note that an app's own page asked to switch", () => {
    beforeEach(() => {
        document.cookie = "ASKED=; Path=/; Max-Age=0";
        document.cookie = "__Host-ASKED=; Path=/; Max-Age=0";
    });

    it("is nothing where no frame left it: an address alone is not the app asking", () => {
        expect(takeAsked("tokens", "bob", N)).toBe(false);
    });

    it("stands once, for the app, the account and the address's one-use value", () => {
        expect(noteAsked("tokens", "bob", N)).toBe(true);
        expect(takeAsked("btcwallet", "bob", N)).toBe(false);
        expect(takeAsked("tokens", "carol", N)).toBe(false);
        expect(takeAsked("tokens", "bob", N2)).toBe(false);
        expect(takeAsked("tokens", "bob", N)).toBe(true);
        expect(takeAsked("tokens", "bob", N)).toBe(false);
    });

    it("two tabs' switches do not take each other's", () => {
        noteAsked("tokens", "bob", N);
        noteAsked("btcwallet", "carol", N2);
        expect(takeAsked("btcwallet", "carol", N2)).toBe(true);
        expect(takeAsked("tokens", "bob", N)).toBe(true);
    });

    it("lasts a minute", () => {
        const at = 1_000_000;
        noteAsked("tokens", "bob", N, at);
        expect(takeAsked("tokens", "bob", N, at + 61_000)).toBe(false);
        noteAsked("tokens", "bob", N, at);
        expect(takeAsked("tokens", "bob", N, at - 1)).toBe(false);
        noteAsked("tokens", "bob", N, at);
        expect(takeAsked("tokens", "bob", N, at + 59_000)).toBe(true);
    });

    it("is made only of names and a one-use value", () => {
        expect(noteAsked("tokens", "Not A Name", N)).toBe(false);
        expect(noteAsked("tokens", "bob", "short")).toBe(false);
        expect(noteAsked("tokens", undefined, N)).toBe(false);
        expect(noteAsked("", "bob", N)).toBe(false);
        expect(askedIn(`tokens.bob.${N}.5~x~tokens.bob.${N}.5.extra~tokens.b.o.b~UPPER.bob.${N}.5`)).toEqual([{ app: "tokens", account: "bob", n: N, at: 5 }]);
    });
});
