// The stand-in for the rule that prices a name (name-price-stand-in.ts): its figures by length, and what a name's own
// letters add. NOT A TEST OF THE RULE: the rule is not in this tree.
import { describe, expect, it } from "vitest";

import { standInLetters, standInQuote } from "./name-price-stand-in";

const PSI = { token: { name: "psi", coin: "" }, precision: 4 };
/** A quote's amount in the token, as a number. */
const psi = (amount: { units: number; precision: number } | undefined) => (amount ? amount.units / 10 ** amount.precision : NaN);
/** A name of `length` characters that adds nothing of its own (digits). */
const plain = (length: number) => "9".repeat(length);

describe("the stand-in's price of a name", () => {
    it("is by the name's length, and the same from 8 on", () => {
        expect.soft([1, 2, 3, 4, 5, 6, 7, 8, 9, 24].map((length) => psi(standInQuote(plain(length), PSI).total))).toEqual([1_000_000, 138_950, 19_307, 2_683, 373, 51.8, 7.2, 1, 1, 1]);
        expect.soft([1, 5, 8, 24].map((length) => standInQuote(plain(length), PSI).band)).toEqual([1, 5, 8, 8]);
    });

    it("adds from nothing to as much again for the name's own letters: the likelier the letters, the more", () => {
        expect.soft(standInLetters("9999")).toBe(0);
        expect.soft(standInLetters("eeee")).toBe(1);
        expect.soft(psi(standInQuote("eeee", PSI).total)).toBe(5_366);
        // (Letters that are written often, against letters that are written seldom, and against digits.)
        const [likely, rare, digits] = ["tone", "jazz", "2026"].map((name) => psi(standInQuote(name, PSI).total));
        expect.soft(likely).toBeGreaterThan(rare);
        expect.soft(rare).toBeGreaterThan(digits);
        expect.soft(digits).toBe(2_683);
        // (The mean of the characters' shares: half of them "e", half digits, is half as much again.)
        expect.soft(psi(standInQuote("e9e9", PSI).total)).toBe(4_024.5);
    });

    it("says the total, and its parts: the length's price and what the letters add", () => {
        const quote = standInQuote("tone", PSI);
        expect.soft(psi(quote.base)).toBe(2_683);
        expect.soft(quote.total.units).toBe((quote.base?.units ?? 0) + (quote.letters?.units ?? 0));
        expect.soft(psi(quote.letters)).toBeGreaterThan(0);
        expect.soft(quote.total.token).toBe(PSI.token);
    });

    it("is said to one place after the point, in the token's own smallest parts", () => {
        // ("ourteam1": 1 psi and 0.4775 of it for its letters.)
        expect.soft(standInQuote("ourteam1", PSI).total).toEqual({ units: 15_000, precision: 4, token: PSI.token });
        expect.soft(standInQuote("ourteam1", { ...PSI, precision: 1 }).total.units).toBe(15);
    });
});
