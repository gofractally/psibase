import { describe, expect, it } from "vitest";

import { amountWords, atomsOf, baseFor, earnedOf, fee, gridPrice, priceKey, priceNumber, priceWords, quoteCeil, quoteFloor, remainingOf } from "./num";

describe("amounts", () => {
    it("writes atoms with the token's precision and no rounding", () => {
        expect(amountWords("12345000", 4)).toBe("1,234.5");
        expect(amountWords("1", 4)).toBe("0.0001");
        expect(amountWords("0", 4)).toBe("0");
        expect(amountWords("18446744073709551615", 0)).toBe("18,446,744,073,709,551,615");
    });
    it("reads what a person typed, or says why not", () => {
        expect(atomsOf("1,234.5", 4)).toEqual({ atoms: "12345000" });
        expect(atomsOf(".1", 4)).toEqual({ atoms: "1000" });
        expect(atomsOf("1.", 4)).toEqual({ atoms: "10000" });
        expect(atomsOf("1,5", 4)).toHaveProperty("problem");
        expect(atomsOf("1.23456", 4)).toHaveProperty("problem");
        expect(atomsOf("0", 4)).toHaveProperty("problem");
        expect(atomsOf("-1", 4)).toHaveProperty("problem");
        expect(atomsOf("1e5", 4)).toHaveProperty("problem");
        expect(atomsOf("18446744073709551616", 0)).toHaveProperty("problem");
    });
});

describe("prices", () => {
    it("the pinned grid price (801, -3) is 100.125", () => {
        expect(priceNumber(801, -3, 4, 4)).toBe(100.125);
        expect(priceWords(100.125)).toBe("100.125");
        expect(gridPrice(100.125, 4, 4, false)).toEqual({ m: 801, x: -3 });
        expect(gridPrice(100.125, 4, 4, true)).toEqual({ m: 801, x: -3 });
    });
    it("a bid is rounded down and an ask up", () => {
        expect(gridPrice(100.2, 4, 4, false)).toEqual({ m: 801, x: -3 });
        expect(gridPrice(100.2, 4, 4, true)).toEqual({ m: 802, x: -3 });
        expect(gridPrice(1, 0, 0, false)).toEqual({ m: 512, x: -9 });
        expect(gridPrice(1023.9, 0, 0, true)).toEqual({ m: 512, x: 1 });
        expect(gridPrice(0, 0, 0, true)).toBeNull();
    });
    it("keys sort by value", () => {
        expect(priceKey(1023, -3) < priceKey(512, -2)).toBe(true);
        expect(priceKey(801, -3) > priceKey(799, -3)).toBe(true);
    });
    it("the pinned figures of the text", () => {
        const ask = { m: 801, x: -3 };
        expect(quoteCeil(200000n, ask)).toBe(20025000n);
        expect(fee(20025000n)).toBe(20025n);
        const acc = (20025000n << 64n) / 300000n;
        expect(acc).toBe(1231320166920112570368n);
        expect(earnedOf(300000n, acc, 0n)).toBe(20025000n);
        expect((50000n * 300000n) / 100000n).toBe(150000n);
        const bid = { m: 799, x: -3 };
        expect(baseFor(1000000n, bid)).toBe(10012n);
        expect(quoteFloor(5000n, bid)).toBe(499375n);
        expect(remainingOf(150000n, 150000n, 450000n)).toBe(50000n);
        expect(remainingOf(5n, 10n, 0n)).toBe(0n);
    });
});
