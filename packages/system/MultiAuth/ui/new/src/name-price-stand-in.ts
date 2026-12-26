// A STAND-IN FOR THE RULE THAT PRICES A NAME. IT IS NOT THE RULE.
//
// The rule itself is another piece of work and is not on the main branch (issue 2784, draft PR 2785: a Rust crate
// made to be shared by a service and a page; a page is to have its figure live from a plugin's `quote(name)`). This
// file stands in for it in THE MOCK of the app's first page (welcome-mock.ts) and nowhere else: no page imports it.
// The making form takes what a name costs through its hooks (`making.watchQuote`, hooks.ts: a total, and the parts
// a quote has), so the rule takes this file's place without the page changing.
//
// ITS FIGURES ARE THE PROPOSED OPENING PRICES, AND NOBODY IS CHARGED THEM TODAY: no market for names exists on any
// chain yet, and on the main branch a name of 8 letters and more is still made for free.
//
// THE STAND-IN:
//   BY THE NAME'S LENGTH    1: 1,000,000 psi   2: 138,950   3: 19,307   4: 2,683   5: 373   6: 51.8   7: 7.2
//                           8 and more: 1
//   PLUS 0 TO 100% OF THAT FOR THE NAME'S OWN LETTERS: likely letters add more, a name of rare letters or of digits
//   almost nothing. THE MEASURE IS A SIMPLE ONE OF THIS FILE'S OWN, AND NOT THE RULE'S: each character has a share
//   from 0 to 1 (how often the letter is written in English, "e" being 1; a digit and a hyphen 0), and a name adds
//   the mean of its characters' shares.
//   The total is said to one place after the point.
import type { NameQuote, Token } from "./hooks";

/** The price of a name by its length, in the token; the last is for that length and every longer one. */
export const STAND_IN_BY_LENGTH = [1_000_000, 138_950, 19_307, 2_683, 373, 51.8, 7.2, 1];

/** How often a letter is written in English, in hundredths of how often "e" is. What is not here (a digit, a hyphen): 0. */
const SHARE: Record<string, number> = { e: 100, t: 71, a: 64, o: 59, i: 55, n: 53, s: 50, h: 48, r: 47, d: 33, l: 32, c: 22, u: 22, m: 19, w: 19, f: 18, g: 16, y: 16, p: 15, b: 10, v: 8, k: 6, j: 1, x: 1, q: 1, z: 1 };

/** What a name's own letters add, from 0 (none of them likely) to 1 (each as likely as a letter can be). */
export const standInLetters = (name: string): number => {
    const characters = [...name];
    return characters.length ? characters.reduce((sum, c) => sum + (SHARE[c] ?? 0), 0) / (100 * characters.length) : 0;
};

/** The stand-in's quote for `name`, in `paid`: the token names are paid in and how many digits it has after the point. */
export const standInQuote = (name: string, paid: { token: Token; precision: number }): NameQuote => {
    const band = Math.min(Math.max([...name].length, 1), STAND_IN_BY_LENGTH.length);
    const one = 10 ** paid.precision;
    // (To one place after the point, in whole parts of the token's smallest.)
    const tenth = Math.max(1, one / 10);
    const amount = (inToken: number) => ({ units: Math.round((inToken * one) / tenth) * tenth, precision: paid.precision, token: paid.token });
    const base = STAND_IN_BY_LENGTH[band - 1];
    const total = amount(base * (1 + standInLetters(name)));
    const priced = amount(base);
    return { total, base: priced, letters: { ...total, units: total.units - priced.units }, band };
};
