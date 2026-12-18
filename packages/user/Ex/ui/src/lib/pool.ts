// THE POOL, in whole numbers: entering with one token or both
// (exchange-design.md section 1.10, its integer procedure), what shares are
// worth, and the pool's curve with the orders stacked on it (the depth
// chart's series).
import type { Level, Pair, PoolEntry, Ppm, Price, Quantity, Ratio } from "../hooks";
import { baseFloor, compare, gridRatio, restsAt, step } from "./price";

const M = 1_000_000n;
const ceilDiv = (a: bigint, b: bigint): bigint => (a + b - 1n) / b;
const min = (a: bigint, b: bigint): bigint => (a < b ? a : b);

/** The whole-number square root, rounded down. */
export function isqrt(n: bigint): bigint {
    if (n < 2n) return n < 0n ? 0n : n;
    let x = 1n << BigInt((n.toString(2).length + 1) >> 1);
    for (;;) {
        const y = (x + n / x) >> 1n;
        if (y >= x) return x;
        x = y;
    }
}

export const fee = (amount: Quantity, ppm: Ppm): Quantity => ceilDiv(amount * BigInt(ppm), M);

/** The largest d in [0, top] with ok(d), where ok holds up to some point and not after it. */
export function largest(top: bigint, ok: (d: bigint) => boolean, from = 0n): bigint {
    let d = min(from, top);
    while (d > 0n && !ok(d)) d -= 1n;
    if (d < top && ok(d + 1n)) {
        // not there yet: widen, then halve
        let lo = d + 1n, stride = 1n; // prettier-ignore
        while (lo + stride <= top && ok(lo + stride)) { lo += stride; stride *= 2n; } // prettier-ignore
        let hi = min(top, lo + stride);
        while (lo < hi) {
            const mid = (lo + hi + 1n) / 2n;
            if (ok(mid)) lo = mid;
            else hi = mid - 1n;
        }
        d = lo;
    }
    return d;
}

const NOTHING: Pair = { base: 0n, quote: 0n };

/** A pool as these sums need it: two reserves and the shares outstanding. */
export type Reserves = { base: Quantity; quote: Quantity; shares: Quantity };
/** The depth chart's two curves at one price: what the pool and the orders would trade from the market price to it, in base atoms. */
export type DepthPoint = { price: Price; pool: Quantity; orders: Quantity };

/**
 * What entering the pool with `a` of base and `b` of quote would do, against the pool alone.
 * The side in excess is sold on the curve (the fee on top, into the pool) until what is left is in the pool's
 * proportion; shares are minted for that; a few atoms can be left over. Every rounding is in the pool's favour:
 * the fee up, what the conversion buys down, shares down, what is paid in up.
 */
export function poolEntry(pool: Reserves, a: Quantity, b: Quantity, feePpm: Ppm): PoolEntry {
    const before: Ratio = { quote: pool.quote, base: pool.base };
    const none: PoolEntry = { shares: 0n, sold: NOTHING, bought: NOTHING, fee: 0n, paid_in: NOTHING, returned: { base: a, quote: b }, price_before: before, price_after: before, levels: 0, whole: true, refused: null };
    if (pool.base <= 0n || pool.quote <= 0n || pool.shares <= 0n || (a <= 0n && b <= 0n)) return none;
    // X is the side in excess; the other case is the mirror.
    const baseOver = a * pool.quote >= b * pool.base;
    const [X, Y, have, other] = baseOver ? [pool.base, pool.quote, a, b] : [pool.quote, pool.base, b, a];
    const F = BigInt(feePpm), T = pool.shares; // prettier-ignore
    const after = (d: bigint) => ({ s: d + fee(d, feePpm), out: (Y * d) / (X + d) });
    const ok = (d: bigint): boolean => {
        const { s, out } = after(d);
        return s <= have && (have - s) * (Y - out) >= (other + out) * (X + s);
    };
    // One token: the short form's root is the start; then the exact test, a step or two.
    const d0 = other === 0n ? (isqrt((2n * M + F) ** 2n * X * X + 4n * (M + F) * M * have * X) - (2n * M + F) * X) / (2n * (M + F)) : 0n;
    const d = largest(have, ok, d0 > 0n ? d0 : 0n);
    const { s, out } = after(d);
    const X1 = X + s, Y1 = Y - out; // prettier-ignore
    let minted = min(((have - s) * T) / X1, ((other + out) * T) / Y1);
    let xIn = ceilDiv(minted * X1, T), yIn = ceilDiv(minted * Y1, T); // prettier-ignore
    if (minted > 0n && (xIn > have - s || yIn > other + out)) {
        minted -= 1n;
        xIn = ceilDiv(minted * X1, T);
        yIn = ceilDiv(minted * Y1, T);
    }
    const pair = (x: bigint, y: bigint): Pair => (baseOver ? { base: x, quote: y } : { base: y, quote: x });
    const end = pair(X1 + xIn, Y1 + yIn);
    return {
        shares: minted,
        sold: pair(s, 0n),
        bought: pair(0n, out),
        fee: s - d,
        paid_in: pair(xIn, yIn),
        returned: pair(have - s - xIn, other + out - yIn),
        price_before: before,
        price_after: { quote: end.quote, base: end.base },
        levels: 0,
        whole: true,
        refused: null,
    };
}

/** What `shares` of the pool are, in both tokens (rounded down). */
export const sharesWorth = (pool: Reserves, shares: Quantity): Pair =>
    pool.shares > 0n ? { base: (pool.base * shares) / pool.shares, quote: (pool.quote * shares) / pool.shares } : NOTHING;
/** All that is in the pool, in one token: both sides are worth the same, so twice either. */
export const poolSize = (pool: Pair, inBase: boolean): Quantity => 2n * (inBase ? pool.base : pool.quote);

/** Base atoms the pool alone trades between its own price and `price`: |sqrt(k / price) - X|. */
export function poolBaseTo(pool: Pair, price: Ratio): Quantity {
    if (pool.base <= 0n || pool.quote <= 0n || price.quote <= 0n) return 0n;
    const at = isqrt((pool.base * pool.quote * price.base) / price.quote);
    return at > pool.base ? at - pool.base : pool.base - at;
}

/** A level's amount in base atoms (a bid holds quote). */
export const levelBase = (l: Level): Quantity => (l.side === "SELL" ? l.remaining : baseFloor(l.remaining, l.price));

/**
 * The depth chart's series, by rising price: at each price, what the pool alone and what the orders would trade from
 * the market price to it (orders: every level at that price or nearer). Out to `span` (parts per million of the
 * pool's price; 0: as far as the furthest order). At most `most` points a side; a price that holds orders is always
 * one of them.
 */
export function depthPoints(pool: Pair, bids: Level[], asks: Level[], span: Ppm, most = 200): DepthPoint[] {
    if (pool.base <= 0n || pool.quote <= 0n) return [];
    const P: Ratio = { quote: pool.quote, base: pool.base };
    const side = (levels: Level[], up: boolean): DepthPoint[] => {
        let first = restsAt(P, up ? "SELL" : "BUY");
        if (!first) return [];
        // (The pool's price can be a grid price: that point is the buyers' side's, once.)
        if (up && compare(gridRatio(first), P) === 0) first = step(first, 1);
        const far = levels.length ? gridRatio(levels[levels.length - 1].price) : null;
        // the edge: span from the price, or the furthest order (3% where there is none)
        const part = BigInt(span || (far ? 0 : 30_000));
        const edge: Ratio | null = part ? { quote: P.quote * (up ? M + part : M - part), base: P.base * M } : far;
        const inside = (p: Price) => !edge || (up ? compare(gridRatio(p), edge) <= 0 : compare(gridRatio(p), edge) >= 0);
        const all: Price[] = [];
        for (let p = first; inside(p) && all.length < 4096; p = step(p, up ? 1 : -1)) all.push(p);
        const stride = Math.max(1, Math.ceil(all.length / most));
        const held = new Set(levels.map((l) => l.price.m + ":" + l.price.x));
        let i = 0, orders = 0n; // prettier-ignore
        const out: DepthPoint[] = [];
        all.forEach((p, n) => {
            const r = gridRatio(p);
            while (i < levels.length && (up ? compare(gridRatio(levels[i].price), r) <= 0 : compare(gridRatio(levels[i].price), r) >= 0)) {
                orders += levelBase(levels[i]);
                i++;
            }
            if (n % stride === 0 || n === all.length - 1 || held.has(p.m + ":" + p.x)) out.push({ price: p, pool: poolBaseTo(pool, r), orders });
        });
        return out;
    };
    return [...side(bids, false).reverse(), ...side(asks, true)];
}
