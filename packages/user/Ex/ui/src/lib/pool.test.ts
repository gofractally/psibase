// Entering the pool (section 1.10), the pool's curve and the depth series, and a take's bounds.
import { describe, expect, it } from "vitest";

import type { Level, MarginMarket, Market, Pool, PoolPoint } from "../hooks";
import { buyCost, buyRoom, carried, depthPoints, enter, fee, interestADay, isqrt, largest, lentOut, lentPart, pairFill, poolBaseTo, poolEntry, sellLastRoom, sellProceeds, sellRoom, sharesWorth } from "./pool";
import { compare, gridRatio } from "./price";
import { take } from "./take";

const pool: Pool = { base: 1_000_000_000n, quote: 2_000_000_000n, fee_base: 0n, fee_quote: 0n, shares: 1_000_000_000n };
/** The product a pool keeps when nothing was traded since its last entry or exit. */
const K = (p: { base: bigint; quote: bigint }) => p.base * p.quote;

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
        const { entry: e, after } = enter(pool, 100_000_000n, 0n, 1000, K(pool));
        expect(e.sold).toEqual({ base: 48_784_431n, quote: 0n });
        expect(e.fee).toBe(48_834n);
        expect(e.bought).toEqual({ base: 0n, quote: 93_030_425n });
        expect(e.shares).toBe(48_784_430n);
        expect(e.paid_in).toEqual({ base: 51_166_734n, quote: 93_030_424n });
        expect(e.returned).toEqual({ base: 1n, quote: 1n });
        expect(e.price_before).toEqual({ quote: 2_000_000_000n, base: 1_000_000_000n });
        // the pool after (the vector's poolChanged): the conversion's fee and the entrant's part of the pot are BESIDE the reserves
        expect(after).toEqual({ base: 1_099_948_782n, quote: 1_999_999_999n, fee_base: 51_217n, fee_quote: 0n, shares: 1_048_784_430n });
        expect(e.price_after).toEqual({ quote: after.quote, base: after.base });
    });
    it("with the other token it is the mirror (vectors/enter-quote-only): the fee is quote", () => {
        const { entry: e, after } = enter(pool, 0n, 200_000_000n, 1000, K(pool));
        expect(e.sold).toEqual({ base: 0n, quote: 97_568_863n });
        expect(e.fee).toBe(97_667n);
        expect(e.bought).toEqual({ base: 46_515_213n, quote: 0n });
        expect(e.shares).toBe(48_784_431n);
        expect(e.paid_in).toEqual({ base: 46_515_213n, quote: 102_333_469n });
        expect(e.returned).toEqual({ base: 0n, quote: 1n });
        expect(after).toEqual({ base: 1_000_000_000n, quote: 2_199_897_567n, fee_base: 0n, fee_quote: 102_432n, shares: 1_048_784_431n });
    });
    it("into a pool of one swollen share (vectors/adv-first-inflation): the conversion sells only what the pool pays for", () => {
        // 1 : 4,096 keeps 4,096, with 9,100 of each token in the pot beside it, all under ONE share; the fee is 10%
        const one: Pool = { base: 1n, quote: 4_096n, fee_base: 9_100n, fee_quote: 9_100n, shares: 1n };
        const { entry: e, after } = enter(one, 1_000_000n, 204_800n, 100_000, 4_096n);
        expect(e.sold).toEqual({ base: 4_095n, quote: 0n });
        expect(e.bought).toEqual({ base: 0n, quote: 4_095n });
        expect(e.fee).toBe(455n);
        expect(e.shares).toBe(22n);
        expect(e.paid_in).toEqual({ base: 300_322n, quote: 200_222n });
        expect(e.returned).toEqual({ base: 695_128n, quote: 8_673n });
        expect(after).toEqual({ base: 94_208n, quote: 23n, fee_base: 219_765n, fee_quote: 209_300n, shares: 23n });
    });
    it("with no fee the conversion is sqrt(X (X + a)) - X", () => {
        const e = poolEntry(pool, 100_000_000n, 0n, 0, K(pool));
        expect(e.fee).toBe(0n);
        expect(e.sold.base).toBe(isqrt(pool.base * (pool.base + 100_000_000n)) - pool.base);
    });
    it("in the pool's proportion nothing is converted and nothing is charged", () => {
        const e = poolEntry(pool, 10_000_000n, 20_000_000n, 1000, K(pool));
        expect(e.sold).toEqual({ base: 0n, quote: 0n });
        expect(e.fee).toBe(0n);
        expect(e.shares).toBe(10_000_000n);
        expect(e.returned).toEqual({ base: 0n, quote: 0n });
    });
    it("the proportion is that of the reserves AND the fees beside them; an entrant pays for its part of both", () => {
        const pot: Pool = { ...pool, fee_base: 10_000_000n, fee_quote: 0n };
        // in the proportion of all the pool holds (1,010 : 2,000): nothing to convert
        const e = enter(pot, 10_100_000n, 20_000_000n, 1000, K(pot));
        expect(e.entry.sold).toEqual({ base: 0n, quote: 0n });
        expect(e.entry.shares).toBe(10_000_000n);
        expect(e.entry.paid_in).toEqual({ base: 10_100_000n, quote: 20_000_000n });
        expect(e.after).toEqual({ base: 1_010_000_000n, quote: 2_020_000_000n, fee_base: 10_100_000n, fee_quote: 0n, shares: 1_010_000_000n });
        // in the proportion of the reserves alone, base is short: quote is converted
        expect(poolEntry(pot, 10_000_000n, 20_000_000n, 1000, K(pot)).sold.quote).toBeGreaterThan(0n);
    });
    it("both tokens in another proportion: only the excess is converted", () => {
        const e = poolEntry(pool, 50_000_000n, 20_000_000n, 1000, K(pool));
        expect(e.sold.base > 0n && e.sold.base < 40_000_000n).toBe(true);
        expect(e.bought.quote > 0n).toBe(true);
    });
    it("whatever is brought: it is accounted for to the atom, nothing comes back negative, and a share is worth no less after", () => {
        let seed = 7;
        const rnd = (top: bigint) => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return (BigInt(seed) * top) / 0x7fffffffn; }; // prettier-ignore
        for (let i = 0; i < 400; i++) {
            const p: Pool = { base: 1000n + rnd(10n ** 12n), quote: 1000n + rnd(10n ** 14n), fee_base: i % 2 ? rnd(10n ** 9n) : 0n, fee_quote: i % 5 ? rnd(10n ** 11n) : 0n, shares: 1000n + rnd(10n ** 12n) };
            const a = i % 3 === 1 ? 0n : rnd(p.base), b = i % 3 === 2 ? 0n : rnd(p.quote), ppm = Number(rnd(100_000n)); // prettier-ignore
            const { entry: e, after } = enter(p, a, b, ppm, K(p));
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
        expect(poolEntry(pool, 0n, 0n, 1000, K(pool)).shares).toBe(0n);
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
    // HALF THE PRICE EACH SIDE (the widest zoom but All). The pool trades X * |sqrt(P / p) - 1| from its price P to p:
    // to 1.5 P it sells 18.35% of its base, to P / 2 it buys 41.42% as much again.
    const X = Number(p.base), P = 1024; // prettier-ignore
    const curve = (price: number) => X * Math.abs(Math.sqrt(P / price) - 1);
    const num = (q: { price: { m: number; x: number } }) => q.price.m * 2 ** q.price.x;
    it("out to half the price each side every grid price is reached: the far points are the edges themselves", () => {
        const every = depthPoints(p, bids, asks, 500_000, 4096);
        expect([every[0].price, every[every.length - 1].price]).toEqual([{ m: 512, x: 0 }, { m: 768, x: 1 }]);
        expect([Number(every[0].pool), Number(every[every.length - 1].pool)].map((v) => Math.round(v / 100))).toEqual([4142, 1835]);
        // (a pool whose price is no grid price, far from 1: the same, to the grid price inside each edge)
        const odd = { base: 123_456_789n, quote: 9_876_543_210_123n }, at = Number(odd.quote) / Number(odd.base); // prettier-ignore
        const far = depthPoints(odd, [], [], 500_000, 4096);
        const [low, high] = [num(far[0]), num(far[far.length - 1])];
        expect([low >= at / 2, low < (at / 2) * (1 + 1 / 512), high <= at * 1.5, high > at * 1.5 * (1 - 1 / 512)]).toEqual([true, true, true, true]);
    });
    it("out to half the price the pool's part is a curve and no straight line: half way out the sellers' side is over the chord from the price to the edge and the buyers' side under it, each by what the pool's rule gives", () => {
        const wide = depthPoints(p, bids, asks, 500_000);
        const side = (up: boolean) => wide.filter((q) => (up ? num(q) > P : num(q) < P));
        /** How far the point nearest half way out is from the straight line between the price (nothing) and the edge. */
        const off = (pts: typeof wide, edge: (typeof wide)[number]) => {
            const half = (P + num(edge)) / 2, mid = pts.reduce((a, q) => (Math.abs(num(q) - half) < Math.abs(num(a) - half) ? q : a)); // prettier-ignore
            const chord = (to: number) => (to * (num(mid) - P)) / (num(edge) - P);
            return { is: Number(mid.pool) - chord(Number(edge.pool)), rule: curve(num(mid)) - chord(curve(num(edge))) };
        };
        const sellers = side(true), buyers = side(false); // prettier-ignore
        const up = off(sellers, sellers[sellers.length - 1]), down = off(buyers, buyers[0]); // prettier-ignore
        // sellers: 10.6% of the pool's base at 1.25 P against a chord of 9.2%; buyers: 15.5% at 0.75 P against a chord of 20.7%
        expect([Math.round(up.rule / 1000), Math.round(down.rule / 1000)]).toEqual([14, -52]);
        expect([Math.abs(up.is - up.rule) < 2, Math.abs(down.is - down.rule) < 2]).toEqual([true, true]);
        // and the orders still step on it: each level counts from its own price outward
        expect([at(513, 1).orders, at(515, 1).orders, at(1022, 0).orders, at(1019, 0).orders]).toEqual([100n, 350n, 100n, 300n]);
        expect(wide.filter((q) => [513, 515].includes(q.price.m) && q.price.x === 1).map((q) => q.orders)).toEqual([100n, 350n]);
    });
});

describe("a take stops where it was told to", () => {
    const p = { base: 1_000_000n, quote: 1_024_000_000n, k: 1_000_000n * 1_024_000_000n };
    const ask = (m: number, remaining: bigint): Level => ({ side: "SELL", price: { m, x: 1 }, remaining });
    const asks = [ask(513, 100n), ask(514, 100n), ask(515, 100n)];
    it("never past the limit: the pool ends at or just inside it, and holds no less than its kept product asks", () => {
        const limit = { quote: 1027n, base: 1n }; // between 513 * 2 and 514 * 2
        const t = take(p, asks, "BUY", 50_000n, limit, 32, 1000);
        expect(t.ended).toBe("limit");
        expect(t.levels).toBe(1);
        expect(t.pool.quote * limit.base <= t.pool.base * limit.quote).toBe(true);
        expect(t.pool.base * t.pool.quote >= p.k).toBe(true);
        expect(t.base + t.left).toBe(50_000n);
        // one more base atom from the pool would have been past the limit
        const X = t.pool.base, Y = t.pool.quote; // prettier-ignore
        expect((Y + buyCost(X, Y, p.k, 1n)) * limit.base > (X - 1n) * limit.quote).toBe(true);
    });
    it("with no order ahead the limit is held on the reserves as they then stand, to the atom", () => {
        // 2,000 : 500 keeps 1,000,000. A buy up to 1 : 1 takes 1,000 for 500: the pool stands at 1,000 : 1,000, at the
        // price exactly. (The hand-over to an ORDER at that price would be one atom before: an order is not the limit.)
        const one = { quote: 1n, base: 1n };
        const t = take({ base: 2_000n, quote: 500n, k: 1_000_000n }, [], "BUY", 5_000n, one, 32, 0);
        expect([t.base, t.quote, t.left, t.ended]).toEqual([1_000n, 500n, 4_000n, "limit"]);
        expect(t.pool).toEqual({ base: 1_000n, quote: 1_000n });
        expect(buyRoom(2_000n, 1_000_000n, one)).toBe(999n);
        // and a sale down to 1 : 1 from the other side: 500 : 2,000 takes 500 for 1,000
        const s = take({ base: 500n, quote: 2_000n, k: 1_000_000n }, [], "SELL", 5_000n, one, 32, 0);
        expect([s.base, s.quote, s.left, s.ended]).toEqual([500n, 1_000n, 4_500n, "limit"]);
        expect(s.pool).toEqual({ base: 1_000n, quote: 1_000n });
    });
    it("with an order ahead both hold, and the smaller ends the pool's part (vectors/take-worst-before-ask)", () => {
        // a market whose base is the cheap token; a buy up to the ask's own price. On the kept product the pool would
        // hand over after 124,887,725; by its reserves it is at the taker's price after 124,887,716
        const cheap = { base: 100_000_000_000n, quote: 1_000_000_000n, k: 100_000_000_000n * 1_000_000_000n };
        const price = { m: 657, x: -16 };
        const t = take(cheap, [{ side: "SELL", price, remaining: 1_000_000n } as Level], "BUY", 125_000_000n, { quote: 657n, base: 65_536n }, 32, 1000);
        expect(buyRoom(cheap.base, cheap.k, gridRatio(price))).toBe(124_887_725n);
        expect([t.base, t.quote, t.fee, t.pool_base, t.levels]).toEqual([125_000_000n, 1_251_565n, 1_254n, 124_887_716n, 1]);
        expect(t.pool).toEqual({ base: 99_875_112_284n, quote: 1_001_250_439n });
        expect(t.book.map((l) => l.remaining)).toEqual([887_716n]);
    });
    it("after the levels one order may cross, the rest is returned", () => {
        const t = take(p, asks, "BUY", 500_000n, null, 2, 1000);
        expect(t.ended).toBe("levels");
        expect(t.levels).toBe(2);
        expect(t.left > 0n).toBe(true);
        expect(t.book.map((l) => l.price.m)).toEqual([515]);
    });
    it("the fee is the part of what is handed over, in the token paid, rounded up, and beside the reserves", () => {
        // 999 and its fee of 1 are 1,000 handed over, of which 0.1% is 1; 1,000 asks for 2 (1.001..., rounded up)
        expect(fee(999n, 1000)).toBe(1n);
        expect(fee(1_000n, 1000)).toBe(2n);
        expect(fee(150_150_151n, 1000)).toBe(150_301n);
        expect(fee(10n, 100_000)).toBe(2n);
        expect(fee(5n, 0)).toBe(0n);
        const t = take(p, [], "SELL", 999n, null, 32, 1000);
        expect(t.fee).toBe(1n);
        expect(take(p, [], "SELL", 1_000n, null, 32, 1000).fee).toBe(2n);
        expect(t.pool.base).toBe(p.base + 999n);
    });
});

describe("the pool is priced from the product it keeps, and hands over to an order where the tested design does", () => {
    // the tested design's own figures (vectors/tested): a pool of 1,000,000,000 : 150,000,000,000 at 0.1%
    const first = { base: 1_000_000_000n, quote: 150_000_000_000n, k: 150_000_000_000_000_000_000n };
    it("its first buy and its first sell of 1,000,000 (tested-first-buy, tested-first-sell)", () => {
        const b = take(first, [], "BUY", 1_000_000n, null, 32, 1000);
        expect([b.base, b.quote, b.fee, b.pool_base]).toEqual([1_000_000n, 150_150_151n, 150_301n, 1_000_000n]);
        expect(b.pool).toEqual({ base: 999_000_000n, quote: 150_150_150_151n });
        const s = take(first, [], "SELL", 1_000_000n, null, 32, 1000);
        expect([s.base, s.quote, s.fee, s.pool_base]).toEqual([1_000_000n, 149_850_149n, 1_002n, 1_000_000n]);
        expect(s.pool).toEqual({ base: 1_001_000_000n, quote: 149_850_149_851n });
    });
    it("the atom one leg rounds is given back by the next: there and back ends where it started", () => {
        // 3 : 10 keeps 30. One sold is paid 10 - ceil(30 / 4) = 2 and the pool stands at 4 : 8; from there one bought
        // costs ceil(30 / 3) - 8 = 2 (from the reserves as they stand it would be ceil(8 / 3) = 3)
        expect(sellProceeds(3n, 10n, 30n, 1n)).toBe(2n);
        expect(buyCost(4n, 8n, 30n, 1n)).toBe(2n);
        expect(sellProceeds(4n, 8n, 30n, 1n)).toBe(2n);
        // a pool that holds more than its product asks: a buy still costs one atom, whatever it buys
        expect(sellProceeds(1000n, 1n, 1000n, 1n)).toBe(0n);
        expect(buyCost(1001n, 1n, 1000n, 1n)).toBe(1n);
        expect(buyCost(1001n, 1n, 1000n, 501n)).toBe(1n);
        expect(buyCost(1001n, 1n, 1000n, 502n)).toBe(2n);
        expect(buyCost(1001n, 1n, 1000n, 0n)).toBe(0n);
        // and a sale into it that would be paid nothing is not made
        const t = take({ base: 1000n, quote: 1n, k: 1000n }, [], "SELL", 5n, null, 32, 0);
        expect([t.base, t.quote, t.left]).toEqual([0n, 0n, 5n]);
    });
    it("a sale ends where the pool is down to its last quote atom: base past it is not taken (vectors/take-pool-minimum)", () => {
        // 20,000 : 4,000 keeps 80,000,000; bought down to its last base atom it stands at 1 : 80,000,000
        const k = 80_000_000n;
        const a = take({ base: 1n, quote: 80_000_000n, k }, [], "SELL", 1_000_000n, null, 32, 1000);
        expect([a.base, a.quote, a.fee, a.left]).toEqual([1_000_000n, 79_999_920n, 1_002n, 0n]);
        // of 1,000,000,000,000 the pool takes the 78,999,999 it pays for (its base reserve is then the product kept) for 79
        const b = take({ ...a.pool, k }, [], "SELL", 1_000_000_000_000n, null, 32, 1000);
        expect([b.base, b.quote, b.fee, b.left]).toEqual([78_999_999n, 79n, 79_080n, 1_000_000_000_000n - 78_999_999n]);
        expect(b.pool).toEqual({ base: 80_000_000n, quote: 1n });
        expect(b.ended).toBe("empty");
        const c = take({ ...b.pool, k }, [], "SELL", 1_000_000n, null, 32, 1000);
        expect([c.base, c.quote, c.left]).toEqual([0n, 0n, 1_000_000n]);
        expect([sellLastRoom(80_000_000n, 1n, k), sellLastRoom(500n, 3n, 1000n), sellLastRoom(1n, 2n, 2n)]).toEqual([0n, 500n, 1n]);
    });
    it("the hand-over to an ask at 150.25 and back to a bid at 150 (tested-hand-over), figure for figure", () => {
        const at = (m: number) => gridRatio({ m, x: -2 });
        expect(buyRoom(first.base, first.k, at(601))).toBe(832_293n);
        expect(sellRoom(first.base, first.quote, first.k, at(599))).toBe(834_377n);
        const up = take(first, [{ side: "SELL", price: { m: 601, x: -2 }, remaining: 300_007n } as Level], "BUY", 900_000n, null, 32, 1000);
        expect([up.base, up.quote, up.fee, up.pool_base, up.levels]).toEqual([900_000n, 135_120_921n, 135_258n, 832_293n, 1]);
        expect(up.pool).toEqual({ base: 999_167_707n, quote: 150_124_947_944n });
        expect(up.book.map((l) => l.remaining)).toEqual([232_300n]);
        // one atom more of the pool before the order would be one too many, one less one too few
        expect(buyRoom(up.pool.base, first.k, at(601))).toBe(0n);
        const down = take({ ...up.pool, k: first.k }, [{ side: "BUY", price: { m: 600, x: -2 }, remaining: 45_001_650n } as Level], "SELL", 950_000n, null, 32, 1000);
        expect([down.base, down.quote, down.fee, down.pool_base, down.levels]).toEqual([950_000n, 142_603_994n, 952n, 832_293n, 1]);
        expect(down.pool).toEqual({ base: 1_000_000_000n, quote: 150_000_000_000n });
        expect(down.book.map((l) => l.remaining)).toEqual([27_345_600n]);
    });
    it("a bid taken whole is paid the base its whole quote buys (tested-bid-filled-whole), figure for figure", () => {
        // a bid for 300,011 at 149.75 holds 44,926,648 quote (44,926,647.25 rounded up), which 300,012 base buy
        const bid = (remaining: bigint) => [{ side: "BUY", price: { m: 599, x: -2 }, remaining } as Level];
        const t = take(first, bid(44_926_648n), "SELL", 1_150_000n, null, 32, 1000);
        expect([t.base, t.quote, t.fee, t.pool_base, t.levels]).toEqual([1_150_000n, 172_316_568n, 1_153n, 849_988n, 1]);
        expect(t.pool).toEqual({ base: 1_000_849_988n, quote: 149_872_610_080n });
        expect(t.book).toEqual([]);
        // at the level alone (the pool stands where it hands over): exactly the base that buys it all, and one atom under
        const at = { ...t.pool, k: first.k };
        const all = take(at, bid(44_926_648n), "SELL", 300_012n, gridRatio({ m: 599, x: -2 }), 32, 0);
        expect([all.base, all.quote, all.pool_base, all.left]).toEqual([300_012n, 44_926_648n, 0n, 0n]);
        expect(all.book).toEqual([]);
        // 300,011 * 149.75 = 44,926,647.25, rounded down: one quote atom is left, which cannot buy an atom, and the bid is closed
        const under = take(at, bid(44_926_648n), "SELL", 300_011n, gridRatio({ m: 599, x: -2 }), 32, 0);
        expect([under.base, under.quote, under.pool_base, under.left]).toEqual([300_011n, 44_926_647n, 0n, 0n]);
        expect(under.book).toEqual([]);
        // and a part that leaves the bid able to buy stays in the book
        const part = take(at, bid(44_926_648n), "SELL", 100_000n, gridRatio({ m: 599, x: -2 }), 32, 0);
        expect([part.base, part.quote]).toEqual([100_000n, 14_975_000n]);
        expect(part.book.map((l) => l.remaining)).toEqual([29_951_648n]);
    });
});

describe("a new market of two tokens a pool already prices: the one amount follows from the other", () => {
    const token = (id: number, precision: number) => ({ id, name: `t${id}`, precision, listable: true });
    const market = (id: number, base: number, quote: number, share: number, reserves: { base: bigint; quote: bigint; shares: bigint }, fee = 1000): Market => ({
        id, base: token(base, 8), quote: token(quote, 4), fee_ppm: fee, share_token: share, side_pool_of: null, pool: { ...reserves, fee_base: 999n, fee_quote: 999n },
        best_bid: null, best_ask: null, last: null, prev_close: null, day: null, base_name: "", quote_name: "",
    }); // prettier-ignore
    // 3 of token 3 and 1,000 of token 2 in the pool, 7 shares (token 5): nothing here divides evenly.
    const M = market(1, 3, 2, 5, { base: 300_000_000n, quote: 10_000_000n, shares: 700_000_000n });

    it("shares against a token of their pool: a share is worth twice its part of that side, as the Pool tab counts it, rounded down; the shares for an amount never ask more than it", () => {
        const inQuote = pairFill(5, 2, [M])!, inBase = pairFill(5, 3, [M])!; // prettier-ignore
        // one share: its part of the 1,000 is 142.8571(4…), of the 3 it is 0.42857142(8…): twice each, the last place cut
        expect([inQuote.one, inQuote.toQuote(100_000_000n), inBase.toQuote(100_000_000n)]).toEqual(["base", 2_857_142n, 85_714_284n]);
        // (that is arithmetic: the pair is locked to it, whichever way round the new market has the two)
        expect([inQuote.lock, inBase.lock, pairFill(3, 5, [M])!.lock]).toEqual([true, true, true]);
        expect(inQuote.toQuote(100_000_000n)).toBe(2n * sharesWorth(M.pool, 100_000_000n).quote);
        // the other way: 285.7142 pays for no whole share (0.9999997 of one), and that many shares are worth no more than it
        expect(inQuote.toBase(2_857_142n)).toBe(99_999_970n);
        expect(inQuote.toQuote(inQuote.toBase(2_857_142n)) <= 2_857_142n).toBe(true);
        expect(inBase.toBase(85_714_284n)).toBe(99_999_998n);
    });
    it("the shares may be what the market is priced in: the same worth, the other way round", () => {
        const f = pairFill(3, 5, [M])!;
        expect([f.one, f.toBase(100_000_000n), f.toQuote(85_714_284n)]).toEqual(["quote", 85_714_284n, 99_999_998n]);
    });
    it("the two tokens of a market there is: that market's pool's price, written as its price line writes a price, either way round, and never the pool's bare ratio; without a pool the last trade's; of two such markets the one whose pool holds more of the token priced in", () => {
        const same = pairFill(3, 2, [M])!, turned = pairFill(2, 3, [M])!; // prettier-ignore
        // the pool's ratio is 333.3333(3…); the price line writes 333.33, and that is the price: 1 of token 3 is 333.33 of token 2
        expect([same.one, same.toQuote(100_000_000n), same.toBase(3_333_300n), turned.toQuote(3_333_300n), turned.toBase(100_000_000n)]).toEqual(["base", 3_333_300n, 100_000_000n, 100_000_000n, 3_333_300n]);
        // (what does not divide is rounded down: 1 of token 2 is 0.00300003(0…) of token 3; an atom of token 3 is no atom of token 2)
        expect([same.toBase(10_000n), turned.toQuote(10_000n), same.toQuote(1n)]).toEqual([300_003n, 300_003n, 0n]);
        // (that is a proposal: a market of the same two tokens may start at a price of its maker's own)
        expect([same.lock, turned.lock]).toEqual([false, false]);
        // A pool a hair beside the price the page shows (100,624.9999 a token; the last trade was at 100,625.00): written
        // as the line writes a price it is 100,625.00, ROUNDED and not cut, and half a token is 50,312.5; the other way
        // round, 50,312.5 is half a token. So too where nothing has traded yet.
        const traded: Market = { ...market(4, 3, 2, 7, { base: 1_000_000_000n, quote: 10_062_499_990n, shares: 1n }), last: { quote: 1_006_250_000n, base: 100_000_000n } };
        expect([pairFill(3, 2, [traded])!.toQuote(50_000_000n), pairFill(2, 3, [traded])!.toQuote(503_125_000n)]).toEqual([503_125_000n, 50_000_000n]);
        expect(pairFill(3, 2, [{ ...traded, last: null }])!.toQuote(50_000_000n)).toBe(503_125_000n);
        // THE POOL'S PRICE, NOT THE LAST TRADE'S: the pool at 63,990.12 and the last trade at 64,000.00, one token is 63,990.12.
        const apart: Market = { ...market(5, 3, 2, 8, { base: 1_000_000_000n, quote: 6_399_012_000n, shares: 1n }), last: { quote: 640_000_000n, base: 100_000_000n } };
        expect(pairFill(3, 2, [apart])!.toQuote(100_000_000n)).toBe(639_901_200n);
        // No pool to read a price from: the last trade's price as the line writes it, either way round; with neither, nothing.
        const poolless: Market = { ...apart, id: 8, pool: { ...apart.pool, base: 0n, quote: 0n, shares: 0n } };
        expect([pairFill(3, 2, [poolless])!.toQuote(100_000_000n), pairFill(2, 3, [poolless])!.toBase(100_000_000n), pairFill(3, 2, [{ ...poolless, last: null }])]).toEqual([640_000_000n, 640_000_000n, null]);
        // (a market that has a pool goes before one that has none, wherever it stands in the list)
        expect([pairFill(3, 2, [poolless, apart])!.market.id, pairFill(3, 2, [apart, poolless])!.market.id]).toEqual([5, 5]);
        // A price far under 1 is written with the places that say it (0.000007500): a million of the token is 7.5 of the other.
        const cheap = market(6, 3, 2, 9, { base: 100_000_000_000_000n, quote: 75_000n, shares: 1n });
        expect([pairFill(3, 2, [cheap])!.toQuote(100_000_000_000_000n), pairFill(3, 2, [cheap])!.toBase(75_000n)]).toEqual([75_000n, 100_000_000_000_000n]);
        // (a price whose line could only write noughts prices nothing)
        expect(pairFill(3, 2, [market(7, 3, 2, 10, { base: 10n ** 30n, quote: 1n, shares: 1n })])).toBeNull();
        const deeper = market(2, 3, 2, 6, { base: 300_000_000n, quote: 12_000_000n, shares: 1n }, 3000);
        expect([pairFill(3, 2, [M, deeper])!.market.id, pairFill(3, 2, [deeper, M])!.market.id, pairFill(3, 2, [M, deeper])!.toQuote(100_000_000n)]).toEqual([2, 2, 4_000_000n]);
    });
    it("no pool prices the pair: nothing is filled (two tokens with no market; shares against a token that is not of their pool; a pool with nothing in it)", () => {
        const empty = market(3, 8, 9, 10, { base: 0n, quote: 0n, shares: 0n });
        expect([pairFill(3, 4, [M]), pairFill(5, 4, [M]), pairFill(4, 5, [M]), pairFill(10, 9, [empty]), pairFill(8, 9, [empty])]).toEqual([null, null, null, null, null]);
    });
});

describe("what a pool lends now", () => {
    const tokens = { base: 7, quote: 9 };
    const lends: Pool = { base: 1_000_000n, quote: 3_000_000n, fee_base: 0n, fee_quote: 1_000_000n, shares: 1_000_000n };
    const side = (over: Partial<MarginMarket> = {}): MarginMarket => ({
        market: 1, open: true, open_margin_ppm: 1_250_000, as_of: 0,
        base: { token: 7, borrowed: 0n, rate_ppm: 30_000, min_borrow: 1n },
        quote: { token: 9, borrowed: 10_001n, rate_ppm: 50_000, min_borrow: 1n },
        ...over,
    }); // prettier-ignore

    it("a line a token, the quote token first: what is owed of it, the part that is of what the pool has of the token (its side and the fees kept beside it), cut and never rounded up, and the year's rate", () => {
        expect(lentOut(lends, tokens, side())).toEqual([
            // (10,001 of 4,000,000 is 2,500.25 millionths: said as 2,500, not more than is lent)
            { token: 9, amount: 10_001n, part_ppm: 2_500, rate_ppm: 50_000 },
            { token: 7, amount: 0n, part_ppm: 0, rate_ppm: 30_000 },
        ]);
    });

    it("no line where margin is not open, or of a token with no loans' row; a pool that has none of a token says no part of it", () => {
        expect([lentOut(lends, tokens, null), lentOut(lends, tokens, side({ open: false }))]).toEqual([[], []]);
        expect(lentOut(lends, tokens, side({ base: null })).map((l) => l.token)).toEqual([9]);
        expect(lentOut({ ...lends, quote: 0n, fee_quote: 0n }, tokens, side())[0].part_ppm).toBeNull();
    });

    it("the part as it is written: per cent to two places, cut and never rounded up; under a hundredth of a per cent of something lent it says so, and not that none is; nothing lent is 0.00%", () => {
        const line = (amount: bigint, part_ppm: number | null) => lentPart({ token: 9, amount, part_ppm, rate_ppm: 50_000 });
        expect([line(1n, 2_599), line(1n, 100), line(1n, 99), line(1n, 0), line(0n, 0), line(1n, 1_000_000), line(1n, null)]).toEqual(["0.25%", "0.01%", "<0.01%", "<0.01%", "0.00%", "100.00%", null]);
    });

    it("what borrowers pay a day at the rate now: what is owed times the year's rate, by 365, cut", () => {
        // (10,001 at 5% a year is 500.05 a year, 1.37 a day: 1, not 2)
        expect(lentOut(lends, tokens, side()).map(interestADay)).toEqual([1n, 0n]);
        expect(interestADay({ token: 9, amount: 73_000_000n, part_ppm: null, rate_ppm: 50_000 })).toBe(10_000n);
    });
});
