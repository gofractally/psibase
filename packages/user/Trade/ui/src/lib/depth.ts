// The depth chart's figures: what the book and the pool would trade down
// (or up) to each price.
//
// THE BOOK: the running total of the held levels of a side, best first,
// in BASE atoms. The sums are exact integers; a float of each is kept
// beside it for the drawing only.
//
// THE POOL: what the pool alone trades before its price reaches P, by
// the standard's rule 9 (with Amendment 1, A1: fees are kept out of the
// reserves). A buy's pool leg bounded by P takes the largest dx with
//   quote_floor(X - dx, P) >= Y + ceil(Y * dx / (X - dx)),  dx <= X - MIN_POOL
// and a sell's gives the largest dx with dy = floor(Y * dx / (X + dx)),
//   Y - dy >= MIN_POOL  and  quote_ceil(X + dx, P) <= Y - dy.
// `poolSells` and `poolBuys` are those, exactly (what the pointer's
// readout says). The curve between is drawn from the same rule in floats:
// (X - dx)^2 >= X * Y / P, so dx = X - sqrt(X * Y / P), and the mirror.
import { type Price, baseFor, ceilDiv, quoteCeil, quoteFloor } from "./num";
import type { BookSide } from "./store";

export const MIN_POOL = 1000000n;
const U64 = (1n << 64n) - 1n;

/** The largest v in [0, most] for which `ok` holds (true up to a point, false after). */
const largest = (most: bigint, ok: (v: bigint) => boolean): bigint => {
    if (most <= 0n) return 0n;
    if (ok(most)) return most;
    let low = 0n;
    let high = most;
    while (high - low > 1n) {
        const mid = (low + high) >> 1n;
        if (ok(mid)) low = mid;
        else high = mid;
    }
    return low;
};

/** Base atoms a buyer gets from the pool alone before its price passes `p` (rule 9, buy, pool leg). */
export const poolSells = (x: bigint, y: bigint, p: Price): bigint => (x <= MIN_POOL ? 0n : largest(x - MIN_POOL, (v) => v === 0n || quoteFloor(x - v, p) >= y + ceilDiv(y * v, x - v)));

/** Base atoms a seller gives the pool alone before its price falls past `p` (rule 9, sell, pool leg). */
export const poolBuys = (x: bigint, y: bigint, p: Price): bigint =>
    x === 0n
        ? 0n
        : largest(U64 - x, (v) => {
              if (v === 0n) return true;
              const dy = (y * v) / (x + v);
              return y - dy >= MIN_POOL && quoteCeil(x + v, p) <= y - dy;
          });

/** The same two, in floats, for the curve: `price` in quote atoms for one base atom. */
export const poolSellsAbout = (x: number, y: number, price: number): number => Math.max(0, Math.min(x - 1e6, x - Math.sqrt((x * y) / price)));
export const poolBuysAbout = (x: number, y: number, price: number): number => Math.max(0, Math.min((x * y) / 1e6 - x, Math.sqrt((x * y) / price) - x));

/** A side of the held book as the chart reads it: best first. */
export type DepthSide = {
    n: number;
    /** Prices in quote ATOMS for one base atom (m * 2^x). */
    prices: Float64Array;
    /** The running total in base atoms through each level, for drawing. */
    cum: Float64Array;
    /** The same, exact. */
    exact: bigint[];
    /** The node has levels past the last one held: the chart marks that edge. */
    more: boolean;
};

/** The running totals of one side. A bid offers quote: its size in base is what that buys at its price. */
export const depthSide = (side: BookSide): DepthSide => {
    const n = side.keys.length;
    const prices = new Float64Array(n);
    const cum = new Float64Array(n);
    const exact: bigint[] = new Array(n);
    let total = 0n;
    for (let i = 0; i < n; i++) {
        const row = side.rows.get(side.keys[i])!;
        const r = BigInt(row.remaining);
        total += side.bid ? baseFor(r, row) : r;
        prices[i] = row.m * 2 ** row.x;
        cum[i] = Number(total);
        exact[i] = total;
    }
    return { n, prices, cum, exact, more: side.more };
};

/** The book's running total at a price: through every level at least as good. 0: none. */
export const bookAt = (d: DepthSide, bid: boolean, price: number): bigint => {
    let low = 0;
    let high = d.n;
    while (low < high) {
        const mid = (low + high) >> 1;
        if (bid ? d.prices[mid] >= price : d.prices[mid] <= price) low = mid + 1;
        else high = mid;
    }
    return low === 0 ? 0n : d.exact[low - 1];
};

/** A side's line: x in pixels, the pool's part and the whole (pool and book) in base atoms. */
export type Trace = { n: number; x: Float64Array; pool: Float64Array; total: Float64Array; max: number };

export const newTrace = (): Trace => ({ n: 0, x: new Float64Array(256), pool: new Float64Array(256), total: new Float64Array(256), max: 0 });

const STEPS = 48;

/**
 * One side's line from the pool's price `from` out to the window's edge
 * `to` (prices in quote atoms for a base atom). `STEPS` points of the
 * pool's curve, and a step at each held level inside the window; levels
 * that fall on one pixel column are one step (the drawing is bounded by
 * the chart's width, not by how many levels are held).
 */
export const trace = (out: Trace, d: DepthSide, bid: boolean, from: number, to: number, x: number, y: number, px: (price: number) => number): Trace => {
    const pool = bid ? poolBuysAbout : poolSellsAbout;
    let n = 0;
    let i = 0;
    let cum = 0;
    let max = 0;
    let stepAt = NaN;
    const push = (at: number, pl: number, total: number) => {
        if (n === out.x.length) {
            for (const name of ["x", "pool", "total"] as const) {
                const wider = new Float64Array(n * 2);
                wider.set(out[name]);
                out[name] = wider;
            }
        }
        out.x[n] = at;
        out.pool[n] = pl;
        out.total[n] = total;
        if (total > max) max = total;
        n += 1;
    };
    // (A level on the wrong side of the pool's price is drawn at the pool's price.)
    const inside = (p: number) => (bid ? Math.min(p, from) : Math.max(p, from));
    for (let s = 0; s <= STEPS; s++) {
        const edge = from + ((to - from) * s) / STEPS;
        while (i < d.n && (bid ? d.prices[i] >= edge : d.prices[i] <= edge)) {
            const p = inside(d.prices[i]);
            const pl = pool(x, y, p);
            const at = Math.round(px(p));
            if (at === stepAt) {
                out.total[n - 1] = pl + d.cum[i];
                if (out.total[n - 1] > max) max = out.total[n - 1];
            } else {
                push(at, pl, pl + cum);
                push(at, pl, pl + d.cum[i]);
                stepAt = at;
            }
            cum = d.cum[i];
            i += 1;
        }
        const pl = pool(x, y, edge);
        push(px(edge), pl, pl + cum);
    }
    out.n = n;
    out.max = max;
    return out;
};

/** The chart's window around the pool's price: ±percent (0.05 to 25). The old page's `depthBounds` (packages/user/Exchange/ui/src/charts.js). */
export const depthBounds = (price: number, percent: number): { low: number; high: number } => {
    if (!Number.isFinite(percent) || percent < 0.05 || percent > 25) throw new Error("Choose a depth range from 0.05% to 25%.");
    return { low: price * (1 - percent / 100), high: price * (1 + percent / 100) };
};
