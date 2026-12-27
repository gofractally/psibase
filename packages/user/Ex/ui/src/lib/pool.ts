// THE POOL, in whole numbers: entering with one token or both
// (exchange-design.md section 1.10, its integer procedure), what shares are
// worth, and the pool's curve with the orders stacked on it (the depth
// chart's series).
import type { Level, MarginMarket, Market, Pair, Pool, PoolEntry, PoolPoint, Ppm, Price, Quantity, Ratio, TokenId } from "../hooks";
import { marketPrice, pow10 } from "./num";
import { baseFloor, compare, gridRatio, restsAt, step } from "./price";

const M = 1_000_000n;
const ceilDiv = (a: bigint, b: bigint): bigint => (a + b - 1n) / b;
const min = (a: bigint, b: bigint): bigint => (a < b ? a : b);
const max = (a: bigint, b: bigint): bigint => (a > b ? a : b);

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

/**
 * THE FEE of a part of a trade of which `amount` reaches the pool or the makers: the part `ppm` of what is HANDED OVER
 * for it, fee included, so ceil(amount * ppm / (1,000,000 - ppm)).
 */
export const fee = (amount: Quantity, ppm: Ppm): Quantity => ceilDiv(amount * BigInt(ppm), M - BigInt(ppm));

/**
 * THE POOL'S LEGS, priced from the product K the pool KEEPS: X * Y when it was made and after each entry and exit. A
 * trade does not change it, so the atom one leg rounds (always the pool's way) is given back by the next.
 * Buying `d` costs ceil(K / (X - d)) - Y, and at least one atom; selling `d` pays Y - ceil(K / (X + d)), never all of Y.
 */
export const buyCost = (X: bigint, Y: bigint, K: bigint, d: bigint): bigint => (d <= 0n ? 0n : max(ceilDiv(K, X - d) - Y, 1n));
export const sellProceeds = (X: bigint, Y: bigint, K: bigint, d: bigint): bigint => Y - min(ceilDiv(K, X + d), Y);
/**
 * THE HAND-OVER to an order at the price `at`: the most base a pool leg moves before that order is taken. A buy's leg
 * ends where the base reserve would reach isqrt(K / at) + 1; a sell's where the quote reserve would reach
 * isqrt(K * at) + 1.
 */
export const buyRoom = (X: bigint, K: bigint, at: Ratio): bigint => max(X - (isqrt((K * at.base) / at.quote) + 1n), 0n);
export function sellRoom(X: bigint, Y: bigint, K: bigint, at: Ratio): bigint {
    const limit = isqrt((K * at.quote) / at.base) + 1n;
    return Y > limit ? max(ceilDiv(K, limit) - X, 0n) : 0n;
}
/** With no order ahead a sale ends where the pool is down to its LAST quote atom (a base reserve of K): base past it would be paid nothing more. */
export const sellLastRoom = (X: bigint, Y: bigint, K: bigint): bigint => (Y > 1n ? max(K - X, 0n) : 0n);

/**
 * The largest d in [0, top] with ok(d), where ok holds up to some point and not after it (ok(0) is taken to hold).
 * `from` is a guess: the search strides away from it, doubling, then halves; never a step at a time.
 */
export function largest(top: bigint, ok: (d: bigint) => boolean, from = 0n): bigint {
    if (top <= 0n) return 0n;
    let lo = min(from > 0n ? from : 0n, top), hi: bigint, stride = 1n; // prettier-ignore
    if (ok(lo)) {
        // lo holds: stride up to the first that does not (or the top)
        for (hi = lo; hi < top; stride *= 2n) {
            const next = min(top, hi + stride);
            if (!ok(next)) { hi = next - 1n; break; } // prettier-ignore
            lo = hi = next;
        }
        if (lo === top) return top;
    } else {
        // lo does not hold: stride down to one that does (0 does)
        for (hi = lo - 1n; ; stride *= 2n) {
            lo = hi > stride ? hi - stride : 0n;
            if (lo === 0n || ok(lo)) break;
            hi = lo - 1n;
        }
    }
    while (lo < hi) {
        const mid = (lo + hi + 1n) / 2n;
        if (ok(mid)) lo = mid;
        else hi = mid - 1n;
    }
    return lo;
}

const NOTHING: Pair = { base: 0n, quote: 0n };

/** A pool as these sums need it: two reserves and the shares outstanding. */
export type Reserves = { base: Quantity; quote: Quantity; shares: Quantity };
/** The depth chart's two curves at one price: what the pool and the orders would trade from the market price to it, in base atoms. */
export type DepthPoint = { price: Price; pool: Quantity; orders: Quantity };

/**
 * ENTERING THE POOL with `a` of base and `b` of quote, against the pool alone (build/actions.md rule 4; the worked
 * example is vectors/enter-worked-example). The pool's PROPORTION is that of all it holds: the reserves X, Y and the
 * fees kept beside them FX, FY. The side in excess is sold on the pool's curve (its kept product `k`), the fee INTO
 * THE FEE POT, until what is left is in that proportion; then the most shares are minted that what is left pays for,
 * of the reserves and of the pot alike. Every rounding is in the pool's favour: the fee up, what the conversion buys
 * down, shares down, what is paid in up. Returns the entry and the pool after it (whose kept product is its X * Y).
 */
export function enter(pool: Pool, a: Quantity, b: Quantity, feePpm: Ppm, k: Quantity): { entry: PoolEntry; after: Pool } {
    const before: Ratio = { quote: pool.quote, base: pool.base };
    const none: PoolEntry = { shares: 0n, sold: NOTHING, bought: NOTHING, fee: 0n, paid_in: NOTHING, returned: { base: a, quote: b }, price_before: before, price_after: before, levels: 0, whole: true, refused: null };
    if (pool.base <= 0n || pool.quote <= 0n || pool.shares <= 0n || (a <= 0n && b <= 0n)) return { entry: none, after: pool };
    // The side in excess is sold. Selling base, the leg is so much base IN; buying base (quote in excess), the leg is
    // so much base OUT and what it costs, rounded up: either way the leg is counted in base, as a take's is.
    const sells = a * (pool.quote + pool.fee_quote) > b * (pool.base + pool.fee_base), buys = a * (pool.quote + pool.fee_quote) < b * (pool.base + pool.fee_base); // prettier-ignore
    const F = BigInt(feePpm), T = pool.shares, X = pool.base, Y = pool.quote, RX = X + pool.fee_base, RY = Y + pool.fee_quote; // prettier-ignore
    let p: Pool = pool, left: Pair = { base: a, quote: b }, sold = NOTHING, bought = NOTHING, charged = 0n; // prettier-ignore
    if (sells) {
        const leg = (d: bigint) => ({ s: d + fee(d, feePpm), out: sellProceeds(X, Y, k, d) });
        // One token: the short form's root is the guess; then the exact test.
        const guess = b === 0n ? (isqrt((2n * M - F) ** 2n * X * X + 4n * M * (M - F) * a * X) - (2n * M - F) * X) / (2n * M) : 0n;
        const d = largest(min(a, sellLastRoom(X, Y, k)), (d) => { const { s, out } = leg(d); return s <= a && (a - s) * (RY - out) >= (b + out) * (RX + s); }, guess); // prettier-ignore
        const { s, out } = leg(d);
        [sold, bought, charged] = [{ base: d, quote: 0n }, { base: 0n, quote: out }, s - d];
        left = { base: a - s, quote: b + out };
        p = { ...pool, base: X + d, quote: Y - out, fee_base: pool.fee_base + charged };
    } else if (buys) {
        const leg = (d: bigint) => { const pay = buyCost(X, Y, k, d); return { s: pay + fee(pay, feePpm), pay }; }; // prettier-ignore
        const d = largest(X - 1n, (d) => { const { s } = leg(d); return s <= b && (b - s) * (RX - d) >= (a + d) * (RY + s); }); // prettier-ignore
        const { s, pay } = d > 0n ? leg(d) : { s: 0n, pay: 0n };
        [sold, bought, charged] = [{ base: 0n, quote: pay }, { base: d, quote: 0n }, s - pay];
        left = { base: a + d, quote: b - s };
        p = { ...pool, base: X - d, quote: Y + pay, fee_quote: pool.fee_quote + charged };
    }
    // the most shares that what is left pays for: its part of the reserves and of the pot, each rounded up
    const costs = (sh: bigint) => ({ x: ceilDiv(p.base * sh, T), fx: ceilDiv(p.fee_base * sh, T), y: ceilDiv(p.quote * sh, T), fy: ceilDiv(p.fee_quote * sh, T) });
    const top = min((left.base * T) / (p.base + p.fee_base), (left.quote * T) / (p.quote + p.fee_quote));
    const minted = largest(top, (sh) => { const c = costs(sh); return c.x + c.fx <= left.base && c.y + c.fy <= left.quote; }, top); // prettier-ignore
    const c = costs(minted);
    const after: Pool = { base: p.base + c.x, quote: p.quote + c.y, fee_base: p.fee_base + c.fx, fee_quote: p.fee_quote + c.fy, shares: T + minted };
    return {
        entry: {
            shares: minted,
            sold,
            bought,
            fee: charged,
            paid_in: { base: c.x + c.fx, quote: c.y + c.fy },
            returned: { base: left.base - c.x - c.fx, quote: left.quote - c.y - c.fy },
            price_before: before,
            price_after: { quote: after.quote, base: after.base },
            levels: 0,
            whole: true,
            refused: null,
        },
        after,
    };
}
export const poolEntry = (pool: Pool, a: Quantity, b: Quantity, feePpm: Ppm, k: Quantity): PoolEntry => enter(pool, a, b, feePpm, k).entry;

/** One interval of the pool charts: a point of the history, or the one before it carried forward (nothing changed, no fees). */
export type PoolRow = PoolPoint & { carried: boolean };
/**
 * THE POOL CHARTS' ROWS, oldest first, one for EVERY interval from the oldest point given to `until` (the interval that
 * holds it). The history has a point only for an interval in which the pool changed: where there is none, the pool is
 * as the point before left it and no fee was taken. At most the newest `most` rows.
 */
export function carried(points: PoolPoint[], interval: number, until: number, most: number): PoolRow[] {
    if (!points.length || interval <= 0 || most <= 0) return [];
    const byStart = new Map(points.map((p) => [p.start, p]));
    const oldest = points.reduce((t, p) => (p.start < t ? p.start : t), points[0].start);
    const end = Math.max(until - (until % interval), points.reduce((t, p) => (p.start > t ? p.start : t), oldest));
    const from = Math.max(oldest, end - (most - 1) * interval);
    // the state at `from`: the newest point at or before it
    let last = points.filter((p) => p.start <= from).reduce((a, p) => (p.start > a.start ? p : a), byStart.get(oldest)!);
    const rows: PoolRow[] = [];
    for (let t = from; t <= end; t += interval) {
        const p = byStart.get(t);
        if (p) last = p;
        rows.push(p ? { ...p, carried: false } : { ...last, start: t, fee_base: 0n, fee_quote: 0n, carried: true });
    }
    return rows;
}

/** What `shares` of the pool are, in both tokens (rounded down). */
export const sharesWorth = (pool: Reserves, shares: Quantity): Pair =>
    pool.shares > 0n ? { base: (pool.base * shares) / pool.shares, quote: (pool.quote * shares) / pool.shares } : NOTHING;
/**
 * A NEW MARKET OF TWO TOKENS A POOL ALREADY PRICES: nobody has to time the market, the one amount follows from the
 * other. (1) Shares of a market's pool against one of that pool's two tokens: a share is worth twice its part of
 * either side (`sharesWorth`, the figure the Pool tab shows as a share's worth). THAT IS ARITHMETIC, and the pair is
 * `lock`ed to it: one amount is the person's, the other is what it is worth. (2) The two tokens of a market there
 * is (a market of the same two at another fee is a market of its own): THAT MARKET'S POOL'S PRICE, WRITTEN AS ITS
 * PRICE LINE WRITES A PRICE (`marketPrice`: its places and its rounding, and no other; never the pool's bare ratio,
 * which is a hair beside what the page shows: half a token at 100,625.00 is 50,312.5 and not 50,312.4999). THE
 * POOL'S, NOT THE LAST TRADE'S: a second pool opened at a last trade that the first pool has left behind is traded
 * against at once by whoever sees the two stand apart, and a default must not cost the person who takes it. Where
 * that market has no pool to read a price from, its last trade's price as the line writes it; where neither,
 * nothing is proposed. Of several such markets, the one whose pool holds the most of the token priced in. THAT IS A
 * PROPOSAL (`lock` false): the other amount is filled at it and may be typed over, and the new market then starts at
 * a price of its maker's own. `toQuote`, `toBase`: the other amount, ROUNDED DOWN to its own token's atoms, so the
 * pair never asks more than was typed. `one`: which of the two
 * the price line counts one of (the shares; without shares the token). Null: no pool prices this pair, and nothing
 * is filled.
 */
export type PairFill = { market: Market; one: "base" | "quote"; lock: boolean; toQuote: (base: Quantity) => Quantity; toBase: (quote: Quantity) => Quantity };
export function pairFill(base: TokenId, quote: TokenId, markets: Market[]): PairFill | null {
    for (const m of markets) {
        const side = (t: TokenId) => (t === m.base.id ? "base" : t === m.quote.id ? "quote" : null);
        const of = base === m.share_token ? side(quote) : quote === m.share_token ? side(base) : null;
        if (!of || m.pool.shares <= 0n || m.pool[of] <= 0n) continue;
        const worth = (shares: Quantity) => 2n * sharesWorth(m.pool, shares)[of], sharesFor = (amount: Quantity) => (amount * m.pool.shares) / (2n * m.pool[of]); // prettier-ignore
        return base === m.share_token ? { market: m, one: "base", lock: true, toQuote: worth, toBase: sharesFor } : { market: m, one: "quote", lock: true, toQuote: sharesFor, toBase: worth };
    }
    let best: PairFill | null = null, most = -1n; // prettier-ignore
    for (const m of markets) {
        const same = m.base.id === base && m.quote.id === quote, turned = m.base.id === quote && m.quote.id === base; // prettier-ignore
        if (!same && !turned) continue;
        // (of what the new market is priced in, how much that market's pool holds; a pool that holds nothing has no price)
        const pooled = m.pool.base > 0n && m.pool.quote > 0n, Q = !pooled ? 0n : same ? m.pool.quote : m.pool.base; // prettier-ignore
        const price = marketPrice(m), scaled = price.scale(pooled ? price.pool : m.last ? price.last : 0), decimals = price.decimals; // prettier-ignore
        // (that market's own way round: so many atoms of its quote token for an atom of its base, at that price as written)
        const up = scaled * pow10(m.quote.precision), down = pow10(decimals + m.base.precision); // prettier-ignore
        if (Q <= most || scaled <= 0n) continue;
        most = Q;
        const quoteOf = (x: Quantity) => (x * up) / down, baseOf = (y: Quantity) => (y * down) / up; // prettier-ignore
        best = { market: m, one: "base", lock: false, toQuote: same ? quoteOf : baseOf, toBase: same ? baseOf : quoteOf };
    }
    return best;
}

/** All that is in the pool, in one token: both sides are worth the same, so twice either. */
export const poolSize = (pool: Pair, inBase: boolean): Quantity => 2n * (inBase ? pool.base : pool.quote);

/**
 * WHAT A POOL LENDS NOW, a token a line, the quote token first. THE POOL IS THE LENDER: what a borrower owes came out
 * of it, and the interest they pay is added to it, so whoever holds its shares earns their part. `amount`: all that
 * is owed of the token in the market, as its margin side says it (the interest up to now in it). `part_ppm`: that
 * amount in millionths of what the pool has of the token (its side and the fees kept beside it), CUT, never rounded
 * up; null where the pool has none of it. `rate_ppm`: what borrowers pay on it a year, now.
 * No line of a token that has no loans' row, and none at all where margin is not open or its side is not known.
 */
export type Lent = { token: TokenId; amount: Quantity; part_ppm: number | null; rate_ppm: Ppm };
export const lentOut = (pool: Pool, tokens: { base: TokenId; quote: TokenId }, side: MarginMarket | null): Lent[] =>
    !side?.open ? [] : ([[side.quote, tokens.quote, pool.quote + pool.fee_quote], [side.base, tokens.base, pool.base + pool.fee_base]] as const).flatMap(([s, token, has]) =>
        s ? [{ token, amount: s.borrowed, part_ppm: has > 0n ? Number((s.borrowed * M) / has) : null, rate_ppm: s.rate_ppm }] : []); // prettier-ignore
/**
 * A line's part as it is written: per cent to two places, CUT, never more than is lent; "<0.01%" where something is
 * lent and the cut would say none of the pool is. Null where the pool has none of the token.
 */
export const lentPart = (l: Lent): string | null =>
    l.part_ppm === null ? null : l.amount > 0n && l.part_ppm < 100 ? "<0.01%" : (Math.floor(l.part_ppm / 100) / 100).toFixed(2) + "%";
/** What borrowers pay on a line a day at its rate now: the amount times the year's rate, by 365, cut. */
export const interestADay = (l: Lent): Quantity => (l.amount * BigInt(l.rate_ppm)) / (365n * M);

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
