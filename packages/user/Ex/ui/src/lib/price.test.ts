// The price a person types, and where an order with it rests (section 1G).
import { describe, expect, it } from "vitest";

import type { Level, Price, Ratio } from "../hooks";
import { clean, fieldText, parseAmount } from "./num";
import { U64_MAX, compare, fit, gridRatio, leastTake, minimumBase, onGrid, outsideGrid, parsePrice, reach, restsAt, step, tooSmall, withinReach } from "./price";

const value = (p: Price) => p.m * 2 ** p.x;
const level = (m: number, x: number, remaining = 5n): Level => ({ side: "SELL", price: { m, x }, remaining });

describe("what is typed becomes a number as it is typed", () => {
    it("drops what is not a digit, keeps one point and the token's places", () => {
        expect(clean("1,234.5678x9", 4)).toBe("1234.5678");
        expect(clean("1.2.3", 4)).toBe("1.23");
        expect(clean(".5", 4)).toBe("0.5");
        expect(clean("007", 4)).toBe("7");
        expect(clean("12.9", 0)).toBe("12");
    });
    it("an amount is whole atoms, and comes back as the same text", () => {
        expect(parseAmount("0.75", 8)).toBe(75_000_000n);
        expect(parseAmount("25,000", 4)).toBe(250_000_000n);
        expect(parseAmount("1.23456789", 4)).toBe(12_345n);
        expect(parseAmount("", 4)).toBe(0n);
        expect(fieldText(75_000_000n, 8)).toBe("0.75");
        expect(fieldText(250_000_000n, 4)).toBe("25000");
        expect(fieldText(123_456_789n, 8, 4)).toBe("1.2345");
    });
});

describe("a typed price is an exact fraction of atoms", () => {
    it("the design's example: 100,000.37 USD a BTC, precisions 4 and 8", () => {
        // quote = 100000.37 * 10^4 = 1,000,003,700 for base = 10^8, reduced
        const r = parsePrice("100,000.37", 8, 4, "BUY")!;
        expect(r.quote * 100_000_000n).toBe(1_000_003_700n * r.base);
        expect(r.base).toBe(1_000_000n);
    });
    it("every digit typed counts, however many", () => {
        const r = parsePrice("0.123456789012", 4, 4, "BUY")!;
        expect(r.quote * 1_000_000_000_000n).toBe(123_456_789_012n * r.base);
    });
    it("nothing typed, or zero, is no price", () => {
        expect(parsePrice("", 8, 4, "BUY")).toBeNull();
        expect(parsePrice("0.000", 8, 4, "BUY")).toBeNull();
        expect(parsePrice("abc", 8, 4, "SELL")).toBeNull();
    });
    it("a fraction too long for two u64 is rounded, never past what was typed", () => {
        const exact: Ratio = { quote: (1n << 70n) + 12_345n, base: (1n << 69n) + 1n };
        const buy = fit(exact, "BUY")!, sell = fit(exact, "SELL")!; // prettier-ignore
        for (const r of [buy, sell]) expect(r.quote <= U64_MAX && r.base <= U64_MAX && r.quote > 0n && r.base > 0n).toBe(true);
        expect(compare(buy, exact)).toBeLessThanOrEqual(0);
        expect(compare(sell, exact)).toBeGreaterThanOrEqual(0);
        expect(compare(buy, sell)).toBeLessThan(0);
    });
});

describe("rests at: the grid position back from the limit", () => {
    const usd = (text: string, side: "BUY" | "SELL") => parsePrice(text, 4, 4, side)!;
    it("the design's example: a buy at 100,000.00 rests at 99,968.00 (a step of 128)", () => {
        const g = restsAt(usd("100000", "BUY"), "BUY")!;
        expect(g).toEqual({ m: 781, x: 7 });
        expect(value(g)).toBe(99_968);
    });
    it("a sell at the same price rests one position up: 100,096.00", () => {
        const g = restsAt(usd("100000", "SELL"), "SELL")!;
        expect(g).toEqual({ m: 782, x: 7 });
        expect(value(g)).toBe(100_096);
    });
    it("a price that is on the grid rests there, either side", () => {
        expect(restsAt(usd("99968", "BUY"), "BUY")).toEqual({ m: 781, x: 7 });
        expect(restsAt(usd("99968", "SELL"), "SELL")).toEqual({ m: 781, x: 7 });
    });
    it("the mantissa is always 512..1023, also across a doubling", () => {
        // just under 1024 * 2^7 = 131,072: a buy stays at 1023, a sell crosses to 512 of the next exponent
        expect(restsAt(usd("131071", "BUY"), "BUY")).toEqual({ m: 1023, x: 7 });
        expect(restsAt(usd("131071", "SELL"), "SELL")).toEqual({ m: 512, x: 8 });
        expect(restsAt(usd("131072", "BUY"), "BUY")).toEqual({ m: 512, x: 8 });
    });
    it("never past the typed limit, for many prices: a buy at or under it, a sell at or over it, and within one position", () => {
        let seed = 7;
        const rnd = () => (seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_648) / 2_147_483_648;
        for (let i = 0; i < 400; i++) {
            const limit: Ratio = { quote: BigInt(1 + Math.floor(rnd() * 1e9)), base: BigInt(1 + Math.floor(rnd() * 1e6)) };
            const b = restsAt(limit, "BUY")!, s = restsAt(limit, "SELL")!; // prettier-ignore
            for (const g of [b, s]) expect(g.m >= 512 && g.m <= 1023).toBe(true);
            expect(compare(gridRatio(b), limit)).toBeLessThanOrEqual(0);
            expect(compare(gridRatio(s), limit)).toBeGreaterThanOrEqual(0);
            // back, but no further than needed: the next position toward the limit is past it
            expect(compare(gridRatio(step(b, 1)), limit)).toBeGreaterThan(0);
            expect(compare(gridRatio(step(s, -1)), limit)).toBeLessThan(0);
        }
    });
    it("small prices use negative exponents", () => {
        // 0.25 quote atoms per base atom = 512 * 2^-11
        expect(restsAt({ quote: 1n, base: 4n }, "BUY")).toEqual({ m: 512, x: -11 });
        expect(restsAt({ quote: 1n, base: 4n }, "SELL")).toEqual({ m: 512, x: -11 });
    });
    it("outside the grid there is no resting price", () => {
        expect(restsAt({ quote: 1n, base: U64_MAX }, "BUY")).toBeNull();
    });
});

describe("a grid price, the grid's two ends, and a figure typed outside them", () => {
    // (BTC against USD, 8 and 4 places: the grid's highest price, 1023 * 2^64 quote atoms a base atom, as a price of that market: 27 digits)
    const HIGHEST = String(1023n * (1n << 64n) * 10_000n);
    it("a limit is a grid price where it is that price exactly: an order with it rests at the very price it names, bought or sold", () => {
        // 63,984.375 USD a BTC is 819 * 2^-7 quote atoms a base atom. 64,000 lies between two grid prices, and so does
        // that grid price written with two places, rounded up or cut.
        const at: Price = { m: 819, x: -7 };
        expect([onGrid(parsePrice("63984.375", 8, 4, "BUY")!, at), onGrid(parsePrice("63984.375", 8, 4, "SELL")!, at)]).toEqual([true, true]);
        expect([onGrid(parsePrice("64000", 8, 4, "BUY")!, at), onGrid(parsePrice("63984.38", 8, 4, "SELL")!, at), onGrid(parsePrice("63984.37", 8, 4, "BUY")!, at)]).toEqual([false, false, false]);
    });
    it("above the highest price: said of a figure over it by one unit, by one of its last place typed, or by many digits; the highest price itself is not outside", () => {
        expect([outsideGrid(HIGHEST, 8, 4), outsideGrid(String(BigInt(HIGHEST) + 1n), 8, 4), outsideGrid(HIGHEST + ".0001", 8, 4), outsideGrid("2" + "0".repeat(26), 8, 4)]).toEqual([null, "above", "above", "above"]);
    });
    it("below the lowest price, 512 * 2^-64: a token of 55 places priced in one of none says that price exactly, as 5^55; one unit under it is below, and it is not", () => {
        const LOWEST = 5n ** 55n;
        expect([outsideGrid(String(LOWEST), 55, 0), outsideGrid(String(LOWEST - 1n), 55, 0), outsideGrid("27", 18, 0), outsideGrid("28", 18, 0)]).toEqual([null, "below", "below", null]);
    });
    it("nothing typed and nought are no figure, and a figure inside the grid is not outside it", () => {
        expect([outsideGrid("", 8, 4), outsideGrid("0", 8, 4), outsideGrid("0.000", 8, 4), outsideGrid("64000", 8, 4), outsideGrid("0.0001", 8, 4)]).toEqual([null, null, null, null, null]);
    });
    it("it is the figure as typed that is held against the grid, not what an order could carry of it: a purchase's figure over the highest price is read back to a price far under it", () => {
        const far = "2" + "0".repeat(26);
        expect([outsideGrid(far, 8, 4), restsAt(parsePrice(far, 8, 4, "BUY")!, "BUY")]).toEqual(["above", { m: 542, x: 54 }]);
    });
});

describe("the minimum order is one grid position", () => {
    it("the design's figures: 0.00128 BTC at 100,000, 0.001 at 1,000 (in base terms, 1 / m of a unit)", () => {
        expect(minimumBase({ m: 781, x: 7 }, 8)).toBe(128_041n); // ceil(10^8 / 781)
        expect(minimumBase({ m: 1000, x: 0 }, 8)).toBe(100_000n);
        expect(minimumBase({ m: 512, x: 0 }, 8)).toBe(195_313n); // rounded up
    });
    it("with few decimals it is one atom, never none", () => {
        expect(minimumBase({ m: 781, x: 7 }, 2)).toBe(1n);
        expect(minimumBase({ m: 781, x: 7 }, 0)).toBe(1n);
    });
    it("an order under it is too small; at it, not", () => {
        const p = { m: 781, x: 7 };
        expect(tooSmall(128_040n, p, 8)).toBe(true);
        expect(tooSmall(128_041n, p, 8)).toBe(false);
    });
    it("an amount that is no quote atom at the price is too small whatever the minimum", () => {
        // 0.25 quote atoms per base atom: 3 base atoms are 0 quote atoms
        expect(tooSmall(3n, { m: 512, x: -11 }, 0)).toBe(true);
        expect(tooSmall(4n, { m: 512, x: -11 }, 0)).toBe(false);
    });
});

describe("the least a market order hands over", () => {
    it("is the configured figure in atoms of the token paid with, never over one whole token, never under one atom (the model's figures)", () => {
        expect(leastTake(10_000n, 6)).toBe(10_000n);
        expect(leastTake(10_000n, 4)).toBe(10_000n);
        expect(leastTake(10_000n, 2)).toBe(100n);
        expect(leastTake(10_000n, 0)).toBe(1n);
        expect(leastTake(0n, 6)).toBe(1n);
        expect(leastTake(1n, 6)).toBe(1n);
        expect(leastTake(250n, 6)).toBe(250n);
        expect(leastTake(20_000_000n, 6)).toBe(1_000_000n);
    });
});

describe("reach: how far one order goes now", () => {
    const asks = [level(600, 0), level(601, 0), level(603, 0, 0n), level(606, 0), level(610, 0)];
    it("is the price of the last level one order may cross, counting only levels that hold orders", () => {
        expect(reach(asks, 3)).toEqual({ m: 606, x: 0 });
        expect(reach(asks, 4)).toEqual({ m: 610, x: 0 });
        expect(reach(asks, 1)).toEqual({ m: 600, x: 0 });
    });
    it("is nothing where fewer levels hold orders", () => {
        expect(reach(asks, 5)).toBeNull();
        expect(reach([], 32)).toBeNull();
    });
    it("a worst price typed past it is set back to it; one inside it is left as typed", () => {
        const to = { m: 606, x: 0 };
        expect(withinReach({ quote: 700n, base: 1n }, to, "BUY")).toEqual({ worst: { quote: 606n, base: 1n }, setBack: true });
        expect(withinReach({ quote: 605n, base: 1n }, to, "BUY")).toEqual({ worst: { quote: 605n, base: 1n }, setBack: false });
        // a sell reaches DOWN: under the reach is past it
        expect(withinReach({ quote: 500n, base: 1n }, to, "SELL").setBack).toBe(true);
        expect(withinReach({ quote: 607n, base: 1n }, to, "SELL").setBack).toBe(false);
        expect(withinReach({ quote: 700n, base: 1n }, null, "BUY").setBack).toBe(false);
    });
});
