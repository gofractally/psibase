// WHAT A TAKE WOULD DO, worked out on the page from what it holds: the
// pool's two reserves and the levels of the book (the first pages of
// each side). The standard's rule 9 with Amendments 7 to 10, leg by leg,
// in exact integers: the same steps the service makes.
//
// It is an ESTIMATE all the same, and the ticket says "about": the book
// may hold levels the page has not read (then `partial` is set where the
// take ran past what is held), and somebody else may trade first. The
// service's own figures decide; they come back in the account's
// `activity` entry of the take.
//
// THE FEE (Amendment 16, R7) is in the asset PAID, on top: a buy pays
// `quote + fee` of the quote token; a SELL gives `base + fee` of the base
// token and receives the whole `quote`. It is never taken from what is
// received.
import { type Price, baseFor, ceilDiv, fee, priceKey, quoteCeil, quoteFloor } from "./num";

export const MIN_POOL = 1000000n;
export const MAX_LEGS = 32;

/** A level as the estimate needs it: its price and what it still offers (a bid: quote; an ask: base). */
export type EstLevel = { m: number; x: number; remaining: bigint };

export type Estimate = {
    /** Base traded, and the quote for it WITHOUT the fee. */
    base: bigint;
    quote: bigint;
    /** The fee: quote atoms for a buy, base atoms for a sell. */
    fee: bigint;
    /** What the taker gives in all: a buy `quote + fee` (quote token); a sell `base + fee` (base token). */
    pays: bigint;
    /** What the taker receives: a buy `base`; a sell `quote`. */
    gets: bigint;
    /** Of `base`: how much the pool traded, the rest the orders. */
    poolBase: bigint;
    legs: number;
    /** Base asked for and not traded. */
    left: bigint;
    /** Why it ended with something left: the limit price, the most legs of one take, or nothing more to trade with. */
    stopped: "" | "limit" | "legs" | "empty";
    /** The take ran past the levels the page holds of a side that has more: the figures are a floor. */
    partial: boolean;
};

/** A bid level can buy only if what its quote buys is worth at least one quote atom (Amendment 7, G1). */
const canBuy = (r: bigint, p: Price): boolean => quoteFloor(baseFor(r, p), p) >= 1n;

/** The largest v in [0, most] for which `ok(v)` holds (true up to some point, false after). */
const largest = (most: bigint, ok: (v: bigint) => boolean): bigint => {
    if (most <= 0n) return 0n;
    if (ok(most)) return most;
    let [low, high] = [0n, most];
    while (high - low > 1n) {
        const mid = (low + high) / 2n;
        if (ok(mid)) low = mid;
        else high = mid;
    }
    return low;
};

/**
 * A take of `amount` base: `side` 0 buys, 1 sells. `levels`: the side it trades against, BEST FIRST (a buy: the
 * asks, lowest first; a sell: the bids, highest first). `more`: the book has levels past the last one given.
 */
export const estimateTake = (side: number, amount: bigint, limit: Price | null, poolBase: bigint, poolQuote: bigint, levels: readonly EstLevel[], more = false): Estimate => {
    let [x, y] = [poolBase, poolQuote];
    let [left, legs, passed, base, quote, fees, fromPool] = [amount, 0, 0, 0n, 0n, 0n, 0n];
    let stopped: Estimate["stopped"] = "";
    let partial = false;
    let at = 0;
    const limitKey = limit ? priceKey(limit.m, limit.x) : 0;
    // (What is left of the level being traded with; levels before `at` are used up.)
    let r = levels.length > 0 ? levels[0].remaining : 0n;
    const next = () => {
        at += 1;
        r = at < levels.length ? levels[at].remaining : 0n;
    };
    while (left > 0n) {
        if (legs + passed >= MAX_LEGS) {
            stopped = "legs";
            break;
        }
        if (side === 0) {
            while (at < levels.length && r <= 0n) next();
            const a = at < levels.length ? levels[at] : null;
            if (!a && more) partial = true;
            const aKey = a ? priceKey(a.m, a.x) : 0;
            const cheaper = (p: Price) => quoteFloor(x, p) > y;
            if (limit && !cheaper(limit) && (!a || aKey > limitKey)) {
                stopped = "limit";
                break;
            }
            let leg = false;
            if (!a || cheaper(a)) {
                const bound: Price | null = a && (!limit || aKey <= limitKey) ? a : limit;
                const dx = largest(left < x - MIN_POOL ? left : x - MIN_POOL, (v) => v === 0n || !bound || quoteFloor(x - v, bound) >= y + ceilDiv(y * v, x - v));
                if (dx > 0n) {
                    const dy = ceilDiv(y * dx, x - dx);
                    x -= dx;
                    y += dy;
                    [left, base, quote, fees, fromPool] = [left - dx, base + dx, quote + dy, fees + fee(dy), fromPool + dx];
                    leg = true;
                }
            }
            if (!leg) {
                if (!a || (limit && aKey > limitKey)) {
                    stopped = a ? "limit" : "empty";
                    break;
                }
                const d = left < r ? left : r;
                const q = quoteCeil(d, a);
                r -= d;
                [left, base, quote, fees] = [left - d, base + d, quote + q, fees + fee(q)];
            }
            legs += 1;
        } else {
            // Bid levels that cannot buy one atom are passed over (they count toward the most legs).
            let b: EstLevel | null = null;
            for (;;) {
                while (at < levels.length && r <= 0n) next();
                b = at < levels.length ? levels[at] : null;
                if (!b || canBuy(r, b)) break;
                r = 0n;
                passed += 1;
                if (legs + passed >= MAX_LEGS) break;
            }
            if (legs + passed >= MAX_LEGS) {
                stopped = "legs";
                break;
            }
            if (!b && more) partial = true;
            const bKey = b ? priceKey(b.m, b.x) : 0;
            const better = (p: Price) => quoteCeil(x, p) < y;
            if (limit && !better(limit) && (!b || bKey < limitKey)) {
                stopped = "limit";
                break;
            }
            let leg = false;
            if (!b || better(b)) {
                const bound: Price | null = b && (!limit || bKey >= limitKey) ? b : limit;
                const dx = largest(left, (v) => {
                    if (v === 0n) return true;
                    const dy = (y * v) / (x + v);
                    return y - dy >= MIN_POOL && (!bound || quoteCeil(x + v, bound) <= y - dy);
                });
                // (A leg that would pay the taker no quote is not made: Amendments 8 and 9.)
                if (dx > 0n && (y * dx) / (x + dx) > 0n) {
                    const dy = (y * dx) / (x + dx);
                    x += dx;
                    y -= dy;
                    [left, base, quote, fees, fromPool] = [left - dx, base + dx, quote + dy, fees + fee(dx), fromPool + dx];
                    leg = true;
                }
            }
            if (!leg) {
                if (!b || (limit && bKey < limitKey)) {
                    stopped = b ? "limit" : "empty";
                    break;
                }
                const can = baseFor(r, b);
                const d = left < can ? left : can;
                const q = quoteFloor(d, b);
                if (q === 0n) {
                    stopped = "empty";
                    break;
                }
                r -= q;
                if (!canBuy(r, b)) r = 0n;
                [left, base, quote, fees] = [left - d, base + d, quote + q, fees + fee(d)];
            }
            legs += 1;
        }
    }
    return { base, quote, fee: fees, pays: side === 0 ? quote + fees : base + fees, gets: side === 0 ? base : quote, poolBase: fromPool, legs, left, stopped, partial };
};

/**
 * The most base a SELL can name so that `base + fee(base)` is not more than `have` (Amendment 16, R7: the fee of a
 * sell is in base, on top of what is sold). Exact.
 */
export const mostSellable = (have: bigint): bigint => {
    if (have <= 0n) return 0n;
    // d + ceil(d / 1000) <= have. Start just above and step down (at most a few atoms).
    let d = (have * 1000000n) / 1001000n + 1n;
    while (d > 0n && d + fee(d) > have) d -= 1n;
    return d;
};

/**
 * The most base a BUY can name so that what it would pay (quote and fee, by the estimate) is not more than `have`
 * of the quote token. An estimate: the market may move before the take is applied.
 */
export const mostBuyable = (have: bigint, limit: Price | null, poolBase: bigint, poolQuote: bigint, asks: readonly EstLevel[], more = false): bigint => {
    if (have <= 0n) return 0n;
    // (All the base there is to buy as the page sees it: the pool's, less its floor, and the levels'.)
    let most = poolBase > MIN_POOL ? poolBase - MIN_POOL : 0n;
    for (const level of asks) most += level.remaining;
    const pays = (v: bigint) => estimateTake(0, v, limit, poolBase, poolQuote, asks, more);
    return largest(most, (v) => {
        if (v === 0n) return true;
        const e = pays(v);
        // (Past what would trade, a larger amount costs no more: it is not an amount to offer.)
        return e.left === 0n && e.pays <= have;
    });
};
