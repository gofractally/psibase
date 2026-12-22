// The stand-in for what a person's image costs (image-price-stand-in.ts): its three figures and the half.
// NOT A TEST OF THE RULE: neither a name's price nor any charge is in this tree.
import { describe, expect, it } from "vitest";

import { STAND_IN_AVERAGE, STAND_IN_DEAREST, STAND_IN_NAME, standInImagePrices } from "./image-price-stand-in";

const PSI = { token: { name: "PSI", coin: "" }, precision: 4 };
/** An amount in the token, as a number. */
const psi = (amount: { units: number; precision: number }) => amount.units / 10 ** amount.precision;

describe("the stand-in's prices of a person's image", () => {
    it("a picture is the dearest name of 6 letters, and another picture after it half of that", () => {
        const prices = standInImagePrices(PSI);
        expect.soft(psi(prices.picture)).toBe(103.6);
        expect.soft(psi(prices.pictureChange)).toBe(51.8);
        expect.soft(prices.pictureChange.units * 2).toBe(prices.picture.units);
        // (The dearest name of a length: its letters add as much again to the figure by length.)
        expect.soft(psi(prices.picture)).toBe(STAND_IN_NAME[6] * STAND_IN_DEAREST);
    });

    it("the rim's removal is an average name of 4 letters, a name shown an average name of 7", () => {
        const prices = standInImagePrices(PSI);
        expect.soft(psi(prices.noRim)).toBe(3_018.4);
        expect.soft(psi(prices.displayName)).toBe(8.1);
        // (Between the plain figure by length and the dearest: an eighth more than the first.)
        expect.soft(STAND_IN_AVERAGE).toBe(1.125);
        expect.soft(psi(prices.noRim)).toBeGreaterThan(STAND_IN_NAME[4]);
        expect.soft(psi(prices.noRim)).toBeLessThan(STAND_IN_NAME[4] * STAND_IN_DEAREST);
        expect.soft(psi(prices.displayName)).toBeGreaterThan(STAND_IN_NAME[7]);
        expect.soft(psi(prices.displayName)).toBeLessThan(STAND_IN_NAME[7] * STAND_IN_DEAREST);
    });

    it("each is in the token it is paid in, said to one place after the point in that token's own smallest parts", () => {
        const prices = standInImagePrices(PSI);
        expect.soft(prices.noRim).toEqual({ units: 30_184_000, precision: 4, token: PSI.token });
        for (const price of Object.values(prices)) expect.soft(price.token).toBe(PSI.token);
        // (A token with one digit after the point: the same figures, and the half to its smallest part.)
        const coarse = standInImagePrices({ ...PSI, precision: 1 });
        expect.soft([coarse.picture.units, coarse.pictureChange.units, coarse.noRim.units, coarse.displayName.units]).toEqual([1_036, 518, 30_184, 81]);
        // (A token with none: whole tokens.)
        const whole = standInImagePrices({ ...PSI, precision: 0 });
        expect.soft([whole.picture.units, whole.pictureChange.units, whole.noRim.units, whole.displayName.units]).toEqual([104, 52, 3_018, 8]);
    });
});
