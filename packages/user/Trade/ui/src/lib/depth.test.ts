import { describe, expect, it } from "vitest";

import { bookAt, depthBounds, depthSide, newTrace, poolBuys, poolBuysAbout, poolSells, poolSellsAbout, trace } from "./depth";
import { priceKey } from "./num";
import { BookSide } from "./store";

const side = (bid: boolean, levels: [number, number, string][]): BookSide => {
    const s = new BookSide(bid);
    for (const [m, x, remaining] of levels) {
        const key = priceKey(m, x);
        s.keys.push(key);
        s.rows.set(key, { key, m, x, generation: 0, remaining });
    }
    return s;
};

describe("what the pool alone trades to a price", () => {
    it("is the standard's pinned pool leg, exactly", () => {
        // Section 3's pinned numbers: X = 1e9, Y = 1e11, a buy bounded by (801, -3): dx = 624,414.
        expect(poolSells(1_000_000_000n, 100_000_000_000n, { m: 801, x: -3 })).toBe(624_414n);
    });
    it("is nothing at or inside the pool's own price", () => {
        expect(poolSells(1_000_000_000n, 100_000_000_000n, { m: 800, x: -3 })).toBe(0n);
        expect(poolBuys(1_000_000_000n, 100_000_000_000n, { m: 800, x: -3 })).toBe(0n);
    });
    it("a sell's pool leg meets its bound: one atom more would pass it", () => {
        const [x, y, p] = [1_000_000_000n, 100_000_000_000n, { m: 799, x: -3 }];
        const dx = poolBuys(x, y, p);
        expect(dx).toBeGreaterThan(0n);
        const ok = (v: bigint) => ((x + v) * 799n + 7n) / 8n <= y - (y * v) / (x + v);
        expect(ok(dx)).toBe(true);
        expect(ok(dx + 1n)).toBe(false);
    });
    it("the drawn curve is the same rule in floats, within an atom or two", () => {
        expect(Math.abs(poolSellsAbout(1e9, 1e11, 801 / 8) - 624_414)).toBeLessThan(2);
        expect(Math.abs(poolBuysAbout(1e9, 1e11, 799 / 8) - Number(poolBuys(1_000_000_000n, 100_000_000_000n, { m: 799, x: -3 })))).toBeLessThan(2);
        expect(poolSellsAbout(1e9, 1e11, 99)).toBe(0);
        expect(poolBuysAbout(1e9, 1e11, 101)).toBe(0);
    });
});

describe("the book's running totals", () => {
    it("asks add up in base; a bid's quote is what it buys at its price", () => {
        const asks = depthSide(side(false, [[801, -3, "300000"], [802, -3, "50000"]]));
        expect(asks.exact).toEqual([300_000n, 350_000n]);
        expect([...asks.prices]).toEqual([100.125, 100.25]);
        // The pinned bid level: (799, -3) with R = 1,000,000 buys at most 10,012 base.
        const bids = depthSide(side(true, [[799, -3, "1000000"], [798, -3, "997500"]]));
        expect(bids.exact).toEqual([10_012n, 20_012n]);
    });
    it("sums stay exact past 2^53", () => {
        const asks = depthSide(side(false, [[801, -3, "18000000000000000001"], [802, -3, "2"]]));
        expect(asks.exact[1]).toBe(18000000000000000003n);
    });
    it("the total at a price is through every level at least as good", () => {
        const asks = depthSide(side(false, [[801, -3, "3"], [802, -3, "5"], [810, -3, "7"]]));
        expect(bookAt(asks, false, 100)).toBe(0n);
        expect(bookAt(asks, false, 100.125)).toBe(3n);
        expect(bookAt(asks, false, 100.3)).toBe(8n);
        expect(bookAt(asks, false, 500)).toBe(15n);
        const bids = depthSide(side(true, [[799, -3, "799"], [798, -3, "798"]]));
        expect(bookAt(bids, true, 99.9)).toBe(0n);
        expect(bookAt(bids, true, 99.8)).toBe(8n);
        expect(bookAt(bids, true, 1)).toBe(16n);
    });
});

describe("a side's line", () => {
    const px = (p: number) => (p - 98) * 100;
    it("steps at each held level inside the window and carries the pool under it", () => {
        const asks = depthSide(side(false, [[801, -3, "300000"], [802, -3, "50000"], [900, -3, "1"]]));
        const t = trace(newTrace(), asks, false, 100, 102, 1e9, 1e11, px);
        // 49 points of the curve and two for each of the two levels inside; the third level is past the window.
        expect(t.n).toBe(49 + 4);
        expect(t.total[t.n - 1] - t.pool[t.n - 1]).toBe(350_000);
        expect(t.pool[0]).toBe(0);
        expect(t.pool[t.n - 1]).toBeCloseTo(poolSellsAbout(1e9, 1e11, 102), 3);
        expect(t.max).toBe(t.total[t.n - 1]);
    });
    it("is bounded by the chart's width, not by how many levels are held", () => {
        const many: [number, number, string][] = [];
        for (let i = 0; i < 5000; i++) many.push([512 + (i % 512), -3 + Math.floor(i / 512), "1000"]);
        many.sort((a, b) => priceKey(a[0], a[1]) - priceKey(b[0], b[1]));
        const asks = depthSide(side(false, many));
        const wide = (p: number) => (p / asks.prices[4999]) * 600;
        const t = trace(newTrace(), asks, false, 60, asks.prices[4999], 1e9, 6e10, wide);
        expect(t.n).toBeLessThan(49 + 2 * 602);
        expect(t.total[t.n - 1] - t.pool[t.n - 1]).toBe(5_000_000);
    });
});

describe("the window", () => {
    it("is ±percent of the pool's price, as the old page had it", () => {
        expect(depthBounds(100, 2)).toEqual({ low: 98, high: 102 });
        expect(() => depthBounds(100, 30)).toThrow();
    });
});
