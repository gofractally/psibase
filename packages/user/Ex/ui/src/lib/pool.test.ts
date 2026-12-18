// Entering the pool (section 1.10), the pool's curve and the depth series, and a take's bounds.
import { describe, expect, it } from "vitest";

import type { Level, Pool, PoolPoint } from "../hooks";
import { carried, depthPoints, enter, exitEnds, isqrt, largest, poolBaseTo, poolEntry, sharesWorth } from "./pool";
import { compare, gridRatio } from "./price";
import { take } from "./take";

const pool: Pool = { base: 1_000_000_000n, quote: 2_000_000_000n, fee_base: 0n, fee_quote: 0n, shares: 1_000_000_000n };

describe("when a request to leave the pool ends (stage 2, the exit queue)", () => {
    it("is the whole queue with these shares, at the shares a day that can leave, rounded up to the second", () => {
        // 3 shares alone at 2.1 shares a day: 123,428.6 s; behind 6 shares of others: three times that
        expect(exitEnds(1_000, 300_000_000n, 0n, 210_000_000n)).toBe(1_000 + 123_429);
        expect(exitEnds(1_000, 300_000_000n, 600_000_000n, 210_000_000n)).toBe(1_000 + 370_286);
        // nothing asked, or nothing can leave: no time
        expect([exitEnds(1_000, 0n, 600_000_000n, 210_000_000n), exitEnds(1_000, 300_000_000n, 0n, 0n)]).toEqual([null, null]);
    });
});

describe("the whole-number square root", () => {
    it("is rounded down, also for numbers past 2^128", () => {
        expect(isqrt(0n)).toBe(0n);
        expect(isqrt(15n)).toBe(3n);
        expect(isqrt(16n)).toBe(4n);
        const n = (1n << 170n) + 12_345n, r = isqrt(n); // prettier-ignore
        expect(r * r <= n && (r + 1n) * (r + 1n) > n).toBe(true);
    });
});

describe("the largest value that still holds", () => {
    it("is found from any guess, low, high or exact, without walking", () => {
        for (const edge of [0n, 1n, 7n, 1000n, 10n ** 30n]) {
            for (const from of [0n, 1n, edge, edge + 1n, edge * 3n + 5n, 10n ** 31n]) {
                let asked = 0;
                expect(largest(10n ** 31n, (d) => (asked++, d <= edge), from)).toBe(edge);
                expect(asked).toBeLessThan(450);
            }
        }
        expect(largest(5n, () => true, 2n)).toBe(5n);
        expect(largest(0n, () => true)).toBe(0n);
    });
});

describe("entering the pool with one token", () => {
    it("the worked example with the fee pot (vectors/enter-worked-example), figure for figure", () => {
        const { entry: e, after } = enter(pool, 100_000_000n, 0n, 1000);
        expect(e.sold).toEqual({ base: 48_784_455n, quote: 0n });
        expect(e.fee).toBe(48_785n);
        expect(e.bought).toEqual({ base: 0n, quote: 93_030_469n });
        expect(e.shares).toBe(48_784_454n);
        expect(e.paid_in).toEqual({ base: 51_166_758n, quote: 93_030_468n });
        expect(e.returned).toEqual({ base: 2n, quote: 1n });
        expect(e.price_before).toEqual({ quote: 2_000_000_000n, base: 1_000_000_000n });
        // the pool after (the vector's poolChanged): the conversion's fee and the entrant's part of the pot are BESIDE the reserves
        expect(after).toEqual({ base: 1_099_948_833n, quote: 1_999_999_999n, fee_base: 51_165n, fee_quote: 0n, shares: 1_048_784_454n });
        expect(e.price_after).toEqual({ quote: after.quote, base: after.base });
    });
    it("with the other token it is the mirror (vectors/enter-quote-only): the fee is quote", () => {
        const { entry: e, after } = enter(pool, 0n, 200_000_000n, 1000);
        expect(e.sold).toEqual({ base: 0n, quote: 97_568_911n });
        expect(e.fee).toBe(97_569n);
        expect(e.bought).toEqual({ base: 46_515_235n, quote: 0n });
        expect(e.shares).toBe(48_784_455n);
        expect(e.paid_in).toEqual({ base: 46_515_235n, quote: 102_333_517n });
        expect(e.returned).toEqual({ base: 0n, quote: 3n });
        expect(after).toEqual({ base: 1_000_000_000n, quote: 2_199_897_668n, fee_base: 0n, fee_quote: 102_329n, shares: 1_048_784_455n });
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
    it("the proportion is that of the reserves AND the fees beside them; an entrant pays for its part of both", () => {
        const pot: Pool = { ...pool, fee_base: 10_000_000n, fee_quote: 0n };
        // in the proportion of all the pool holds (1,010 : 2,000): nothing to convert
        const e = enter(pot, 10_100_000n, 20_000_000n, 1000);
        expect(e.entry.sold).toEqual({ base: 0n, quote: 0n });
        expect(e.entry.shares).toBe(10_000_000n);
        expect(e.entry.paid_in).toEqual({ base: 10_100_000n, quote: 20_000_000n });
        expect(e.after).toEqual({ base: 1_010_000_000n, quote: 2_020_000_000n, fee_base: 10_100_000n, fee_quote: 0n, shares: 1_010_000_000n });
        // in the proportion of the reserves alone, base is short: quote is converted
        expect(poolEntry(pot, 10_000_000n, 20_000_000n, 1000).sold.quote).toBeGreaterThan(0n);
    });
    it("both tokens in another proportion: only the excess is converted", () => {
        const e = poolEntry(pool, 50_000_000n, 20_000_000n, 1000);
        expect(e.sold.base > 0n && e.sold.base < 40_000_000n).toBe(true);
        expect(e.bought.quote > 0n).toBe(true);
    });
    it("whatever is brought: it is accounted for to the atom, nothing comes back negative, and a share is worth no less after", () => {
        let seed = 7;
        const rnd = (top: bigint) => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return (BigInt(seed) * top) / 0x7fffffffn; }; // prettier-ignore
        for (let i = 0; i < 400; i++) {
            const p: Pool = { base: 1000n + rnd(10n ** 12n), quote: 1000n + rnd(10n ** 14n), fee_base: i % 2 ? rnd(10n ** 9n) : 0n, fee_quote: i % 5 ? rnd(10n ** 11n) : 0n, shares: 1000n + rnd(10n ** 12n) };
            const a = i % 3 === 1 ? 0n : rnd(p.base), b = i % 3 === 2 ? 0n : rnd(p.quote), ppm = Number(rnd(100_000n)); // prettier-ignore
            const { entry: e, after } = enter(p, a, b, ppm);
            expect(e.returned.base >= 0n && e.returned.quote >= 0n).toBe(true);
            const feeBase = e.sold.base > 0n ? e.fee : 0n, feeQuote = e.sold.quote > 0n ? e.fee : 0n; // prettier-ignore
            // what was brought = what the conversion took and its fee - what it gave + what was paid in + what comes back
            expect(e.sold.base + feeBase - e.bought.base + e.paid_in.base + e.returned.base).toBe(a);
            expect(e.sold.quote + feeQuote - e.bought.quote + e.paid_in.quote + e.returned.quote).toBe(b);
            // and all of it that did not come back is in the pool: its reserves or the fees beside them
            expect(after.base + after.fee_base - p.base - p.fee_base).toBe(a - e.returned.base);
            expect(after.quote + after.fee_quote - p.quote - p.fee_quote).toBe(b - e.returned.quote);
            expect(after.shares - p.shares).toBe(e.shares);
            // the curve never falls; a share stands for no less of the curve and no less of either fee pot
            expect(after.base * after.quote >= p.base * p.quote).toBe(true);
            expect(after.base * after.quote * p.shares * p.shares >= p.base * p.quote * after.shares * after.shares).toBe(true);
            expect(after.fee_base * p.shares >= p.fee_base * after.shares && after.fee_quote * p.shares >= p.fee_quote * after.shares).toBe(true);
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

describe("the pool charts' rows", () => {
    const at = (start: number, quote: bigint, fee: bigint): PoolPoint => ({ start, base: 10n, quote, shares: 5n, fee_base: 0n, fee_quote: fee, size_quote: 2n * quote, share_quote: { quote, base: 5n }, share_base: { quote: 10n, base: 5n } });
    // newest first, as the history answers; nothing changed in the intervals at 200, 300 and 500
    const points = [at(600, 40n, 4n), at(400, 30n, 3n), at(100, 20n, 2n), at(0, 10n, 1n)];
    it("one row an interval: where the pool did not change, the point before is carried forward with no fees", () => {
        const rows = carried(points, 100, 650, 100);
        expect(rows.map((r) => [r.start, r.quote, r.fee_quote, r.carried])).toEqual([
            [0, 10n, 1n, false], [100, 20n, 2n, false], [200, 20n, 0n, true], [300, 20n, 0n, true], [400, 30n, 3n, false], [500, 30n, 0n, true], [600, 40n, 4n, false],
        ]); // prettier-ignore
        expect(rows[3].size_quote).toBe(40n);
        // the fees shown are those taken, once
        expect(rows.reduce((t, r) => t + r.fee_quote, 0n)).toBe(10n);
    });
    it("runs on to the interval of now, and keeps to the newest rows asked for, starting from the state then", () => {
        expect(carried(points, 100, 899, 100).map((r) => [r.start, r.quote, r.carried]).slice(-3)).toEqual([[600, 40n, false], [700, 40n, true], [800, 40n, true]]);
        expect(carried(points, 100, 650, 4).map((r) => [r.start, r.quote, r.carried])).toEqual([[300, 20n, true], [400, 30n, false], [500, 30n, true], [600, 40n, false]]);
        expect(carried([], 100, 650, 4)).toEqual([]);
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
