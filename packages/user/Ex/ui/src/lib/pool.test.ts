// Entering the pool (section 1.10), the pool's curve and the depth series, and a take's bounds.
import { describe, expect, it } from "vitest";

import type { Level } from "../hooks";
import { type Reserves, depthPoints, isqrt, poolBaseTo, poolEntry, sharesWorth } from "./pool";
import { compare, gridRatio } from "./price";
import { take } from "./take";

const pool: Reserves = { base: 1_000_000_000n, quote: 2_000_000_000n, shares: 1_000_000_000n };

describe("the whole-number square root", () => {
    it("is rounded down, also for numbers past 2^128", () => {
        expect(isqrt(0n)).toBe(0n);
        expect(isqrt(15n)).toBe(3n);
        expect(isqrt(16n)).toBe(4n);
        const n = (1n << 170n) + 12_345n, r = isqrt(n); // prettier-ignore
        expect(r * r <= n && (r + 1n) * (r + 1n) > n).toBe(true);
    });
});

describe("entering the pool with one token", () => {
    it("the design's worked example, figure for figure", () => {
        const e = poolEntry(pool, 100_000_000n, 0n, 1000);
        expect(e.sold).toEqual({ base: 48_833_240n, quote: 0n }); // d = 48,784,455 and the fee on it
        expect(e.fee).toBe(48_785n);
        expect(e.bought).toEqual({ base: 0n, quote: 93_030_469n });
        expect(e.shares).toBe(48_784_454n);
        expect(e.paid_in).toEqual({ base: 51_166_757n, quote: 93_030_468n });
        expect(e.returned).toEqual({ base: 3n, quote: 1n });
        expect(e.price_before).toEqual({ quote: 2_000_000_000n, base: 1_000_000_000n });
        expect(e.price_after).toEqual({ quote: 1_999_999_999n, base: 1_099_999_997n });
    });
    it("with the other token it is the mirror", () => {
        const mirror: Reserves = { ...pool, base: pool.quote, quote: pool.base };
        const e = poolEntry(mirror, 0n, 100_000_000n, 1000);
        expect(e.sold).toEqual({ base: 0n, quote: 48_833_240n });
        expect(e.bought).toEqual({ base: 93_030_469n, quote: 0n });
        expect(e.shares).toBe(48_784_454n);
        expect(e.paid_in).toEqual({ base: 93_030_468n, quote: 51_166_757n });
    });
    it("with no fee the conversion is sqrt(X (X + a)) - X", () => {
        const e = poolEntry(pool, 100_000_000n, 0n, 0);
        expect(e.fee).toBe(0n);
        expect(e.sold.base).toBe(isqrt(pool.base * (pool.base + 100_000_000n)) - pool.base);
    });
    it("in the pool's proportion nothing is converted and nothing is charged", () => {
        const e = poolEntry(pool, 10_000_000n, 20_000_000n, 1000);
        expect(e.sold).toEqual({ base: 0n, quote: 0n });
        expect(e.fee).toBe(0n);
        expect(e.shares).toBe(10_000_000n);
        expect(e.returned).toEqual({ base: 0n, quote: 0n });
    });
    it("both tokens in another proportion: only the excess is converted, and the holders' share value does not fall", () => {
        const e = poolEntry(pool, 50_000_000n, 20_000_000n, 1000);
        expect(e.sold.base > 0n && e.sold.base < 40_000_000n).toBe(true);
        expect(e.bought.quote > 0n).toBe(true);
        // everything the entrant brought is paid in, converted or returned
        expect(e.paid_in.base + e.sold.base + e.returned.base).toBe(50_000_000n);
        expect(e.paid_in.quote + e.returned.quote).toBe(20_000_000n + e.bought.quote);
        // sqrt(X Y) / T does not fall
        const X = e.price_after.base, Y = e.price_after.quote, T = pool.shares + e.shares; // prettier-ignore
        expect(X * Y * pool.shares * pool.shares >= pool.base * pool.quote * T * T).toBe(true);
    });
    it("whatever is brought: never more is paid in than was brought, the rest comes back, and a share is worth no less after", () => {
        let seed = 7;
        const rnd = (top: bigint) => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return (BigInt(seed) * top) / 0x7fffffffn; }; // prettier-ignore
        for (let i = 0; i < 400; i++) {
            const pool = { base: 1000n + rnd(10n ** 12n), quote: 1000n + rnd(10n ** 14n), shares: 1000n + rnd(10n ** 12n) };
            const a = i % 3 === 1 ? 0n : rnd(pool.base), b = i % 3 === 2 ? 0n : rnd(pool.quote), ppm = Number(rnd(100_000n)); // prettier-ignore
            const e = poolEntry(pool, a, b, ppm);
            expect(e.returned.base >= 0n && e.returned.quote >= 0n).toBe(true);
            // what was brought = what the conversion took (and its fee) - what it gave + what was paid in + what comes back
            expect(e.sold.base - e.bought.base + e.paid_in.base + e.returned.base).toBe(a);
            expect(e.sold.quote - e.bought.quote + e.paid_in.quote + e.returned.quote).toBe(b);
            // the pool after, a share: at least what it was
            const X1 = pool.base + e.sold.base - e.bought.base + e.paid_in.base, Y1 = pool.quote + e.sold.quote - e.bought.quote + e.paid_in.quote, T1 = pool.shares + e.shares; // prettier-ignore
            expect(X1 * Y1 * pool.shares * pool.shares >= pool.base * pool.quote * T1 * T1).toBe(true);
            expect(e.price_after).toEqual({ quote: Y1, base: X1 });
        }
    });
    it("nothing brought, nothing minted", () => {
        expect(poolEntry(pool, 0n, 0n, 1000).shares).toBe(0n);
    });
    it("shares are worth their part of both sides, rounded down", () => {
        expect(sharesWorth(pool, 3n)).toEqual({ base: 3n, quote: 6n });
        expect(sharesWorth({ ...pool, shares: 3n }, 1n)).toEqual({ base: 333_333_333n, quote: 666_666_666n });
    });
});

describe("the depth chart's series", () => {
    // pool price 1024 quote atoms a base atom: 512 * 2^1
    const p = { base: 1_000_000n, quote: 1_024_000_000n };
    const ask = (m: number, remaining: bigint): Level => ({ side: "SELL", price: { m, x: 1 }, remaining });
    const bid = (m: number, quote: bigint): Level => ({ side: "BUY", price: { m, x: 0 }, remaining: quote });
    const asks = [ask(513, 100n), ask(515, 250n)], bids = [bid(1022, 102_200n), bid(1019, 203_800n)]; // prettier-ignore
    const pts = depthPoints(p, bids, asks, 10_000);
    const at = (m: number, x: number) => pts.find((q) => q.price.m === m && q.price.x === x)!;

    it("the pool's curve: |sqrt(k / price) - X| base atoms from its own price to a price", () => {
        expect(poolBaseTo(p, { quote: 1024n, base: 1n })).toBe(0n);
        // to four times the price the pool sells half of its base
        expect(poolBaseTo(p, { quote: 4096n, base: 1n })).toBe(500_000n);
        // to a quarter of the price it buys as much again
        expect(poolBaseTo(p, { quote: 256n, base: 1n })).toBe(1_000_000n);
        expect(at(515, 1).pool).toBe(poolBaseTo(p, gridRatio({ m: 515, x: 1 })));
    });
    it("rises in price, out to the span and no further", () => {
        for (let i = 1; i < pts.length; i++) expect(compare(gridRatio(pts[i - 1].price), gridRatio(pts[i].price))).toBeLessThan(0);
        // 1% each side of 1024: 1013.76 .. 1034.24
        expect(pts[0].price).toEqual({ m: 1014, x: 0 });
        expect(pts[pts.length - 1].price).toEqual({ m: 517, x: 1 });
    });
    it("orders are stacked from the price outward: each level counts at its price and beyond", () => {
        expect(at(512, 1).orders).toBe(0n);
        expect(at(513, 1).orders).toBe(100n);
        expect(at(514, 1).orders).toBe(100n);
        expect(at(515, 1).orders).toBe(350n);
        expect(at(517, 1).orders).toBe(350n);
        // a bid holds quote: 102,200 at 1022 is 100 base; 203,800 at 1019 is 200
        expect(at(1023, 0).orders).toBe(0n);
        expect(at(1022, 0).orders).toBe(100n);
        expect(at(1019, 0).orders).toBe(300n);
        expect(at(1014, 0).orders).toBe(300n);
    });
    it("the pool's part grows away from the price on both sides", () => {
        expect(at(517, 1).pool > at(513, 1).pool).toBe(true);
        expect(at(1014, 0).pool > at(1022, 0).pool).toBe(true);
    });
    it("with many positions it keeps to the most asked for, and never drops a price that holds orders", () => {
        const few = depthPoints(p, bids, asks, 200_000, 10);
        expect(few.length).toBeLessThanOrEqual(2 * 10 + 2 + 4);
        for (const l of [...bids, ...asks]) expect(few.some((q) => q.price.m === l.price.m && q.price.x === l.price.x)).toBe(true);
    });
});

describe("a take stops where it was told to", () => {
    const p = { base: 1_000_000n, quote: 1_024_000_000n };
    const ask = (m: number, remaining: bigint): Level => ({ side: "SELL", price: { m, x: 1 }, remaining });
    const asks = [ask(513, 100n), ask(514, 100n), ask(515, 100n)];
    it("never past the limit: the pool ends at or just inside it, and X * Y does not fall", () => {
        const limit = { quote: 1027n, base: 1n }; // between 513 * 2 and 514 * 2
        const t = take(p, asks, "BUY", 50_000n, limit, 32, 1000);
        expect(t.ended).toBe("limit");
        expect(t.levels).toBe(1);
        expect(t.pool.quote * limit.base <= t.pool.base * limit.quote).toBe(true);
        expect(t.pool.base * t.pool.quote >= p.base * p.quote).toBe(true);
        expect(t.base + t.left).toBe(50_000n);
        // one more base atom from the pool would have been past the limit
        const X = t.pool.base, Y = t.pool.quote; // prettier-ignore
        expect((Y + (Y + X - 2n) / (X - 1n)) * limit.base > (X - 1n) * limit.quote).toBe(true);
    });
    it("after the levels one order may cross, the rest is returned", () => {
        const t = take(p, asks, "BUY", 500_000n, null, 2, 1000);
        expect(t.ended).toBe("levels");
        expect(t.levels).toBe(2);
        expect(t.left > 0n).toBe(true);
        expect(t.book.map((l) => l.price.m)).toEqual([515]);
    });
    it("the fee is on top, in the token paid, rounded up, and beside the reserves", () => {
        const t = take(p, [], "SELL", 1_000n, null, 32, 1000);
        expect(t.fee).toBe(1n);
        expect(take(p, [], "SELL", 1_001n, null, 32, 1000).fee).toBe(2n);
        expect(t.pool.base).toBe(p.base + 1_000n);
    });
});
