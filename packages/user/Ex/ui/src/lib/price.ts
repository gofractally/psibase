// THE PRICE GRID, in whole numbers (exchange-design.md section 1G;
// build/actions.md N1 to N5, N7).
//
// A resting PRICE is (m, x): m * 2^x quote atoms per base atom, with a 10-bit
// m (512..1023). A LIMIT is any exact price, a fraction of two u64. A person
// may type any price: the part of an order that waits rests at the grid
// position BACK from it (a buy: the largest grid price at most the limit; a
// sell: the smallest at least the limit), so nobody buys above or sells
// below what they typed. Prices are compared by cross-multiplication only.
import type { Level, Pair, Price, Quantity, Ratio, Side } from "../hooks";
import { clean, pow10 } from "./num";

export const GRID_BITS = 10;
export const M_MIN = 1 << (GRID_BITS - 1);
export const M_MAX = (1 << GRID_BITS) - 1;
export const X_MIN = -64;
export const X_MAX = 64;
export const U64_MAX = (1n << 64n) - 1n;

const bits = (v: bigint): number => v.toString(2).length;
const gcd = (a: bigint, b: bigint): bigint => {
    while (b) [a, b] = [b, a % b];
    return a;
};
const ceilDiv = (a: bigint, b: bigint): bigint => (a + b - 1n) / b;

/** A grid price as the exact fraction it is. */
export const gridRatio = (p: Price): Ratio => (p.x >= 0 ? { quote: BigInt(p.m) << BigInt(p.x), base: 1n } : { quote: BigInt(p.m), base: 1n << BigInt(-p.x) });

/** -1, 0, 1: a under, equal to, over b. */
export const compare = (a: Ratio, b: Ratio): number => {
    const l = a.quote * b.base, r = b.quote * a.base; // prettier-ignore
    return l < r ? -1 : l > r ? 1 : 0;
};
export const samePrice = (a: Price | null, b: Price | null): boolean => !!a && !!b && a.m === b.m && a.x === b.x;
/** A limit IS the grid price `at`: an order with it rests at the very price it names, whichever side it is of. */
export const onGrid = (limit: Ratio, at: Price): boolean => compare(limit, gridRatio(at)) === 0;
/** The grid's two ends: the lowest and the highest price an order can rest at. */
export const GRID_LOWEST: Price = { m: M_MIN, x: X_MIN };
export const GRID_HIGHEST: Price = { m: M_MAX, x: X_MAX };
/** The order of grid prices. */
export const rank = (p: Price): number => (p.x - X_MIN) * 1024 + p.m;
/** `d` grid positions up (or down). */
export const step = (p: Price, d: number): Price => {
    let { m, x } = p;
    for (let i = Math.abs(d); i > 0; i--) {
        m += Math.sign(d);
        if (m > M_MAX) { m = M_MIN; x++; } // prettier-ignore
        if (m < M_MIN) { m = M_MAX; x--; } // prettier-ignore
    }
    return { m, x };
};

/**
 * A fraction that fits two u64, never past what was typed: for a buy it is at most the exact value, for a sell at least.
 * Null: no such price (it would be zero).
 */
export function fit(r: Ratio, side: Side): Ratio | null {
    if (r.quote <= 0n || r.base <= 0n) return null;
    const g = gcd(r.quote, r.base);
    let quote = r.quote / g, base = r.base / g; // prettier-ignore
    const over = Math.max(bits(quote), bits(base)) - 64;
    if (over > 0) {
        const cut = 1n << BigInt(over);
        if (side === "BUY") { quote = quote / cut; base = ceilDiv(base, cut); } // prettier-ignore
        else { quote = ceilDiv(quote, cut); base = base / cut; } // prettier-ignore
        // (Rounding up can carry into a 65th bit: one more halving, the same way.)
        if (quote > U64_MAX) { quote = ceilDiv(quote, 2n); base = base / 2n; } // prettier-ignore
        if (base > U64_MAX) { base = ceilDiv(base, 2n); quote = quote / 2n; } // prettier-ignore
    }
    return quote > 0n && base > 0n ? { quote, base } : null;
}

/**
 * The price a person typed, as quote atoms per base atom. Any text: what is not a digit or the point is dropped
 * (as the field itself does), and every digit typed counts, however many. Null: no price yet (empty, or zero).
 */
export function parsePrice(text: string, basePrecision: number, quotePrecision: number, side: Side): Ratio | null {
    const s = clean(text, 40);
    if (!s) return null;
    const [whole, part = ""] = s.split(".");
    const digits = BigInt((whole || "0") + part);
    if (digits === 0n) return null;
    return fit({ quote: digits * pow10(quotePrecision), base: pow10(part.length) * pow10(basePrecision) }, side);
}

/**
 * A TYPED FIGURE THAT IS OUTSIDE THE GRID: "below" its lowest price, "above" its highest. Null: it is inside the grid,
 * or it is no figure at all (nothing typed, nought). EXACT: the figure as typed, every digit of it, held against the
 * grid's two ends as whole numbers. It is NOT first made to fit two u64 (`fit`, which brings a long figure back
 * toward its side): what is asked here is where the figure the person typed stands, not what an order could carry.
 */
export function outsideGrid(text: string, basePrecision: number, quotePrecision: number): "below" | "above" | null {
    const [whole, part = ""] = clean(text, 40).split(".");
    const digits = BigInt((whole || "0") + part);
    if (digits === 0n) return null;
    const typed: Ratio = { quote: digits * pow10(quotePrecision), base: pow10(part.length) * pow10(basePrecision) };
    return compare(typed, gridRatio(GRID_LOWEST)) < 0 ? "below" : compare(typed, gridRatio(GRID_HIGHEST)) > 0 ? "above" : null;
}

/**
 * Where an order with this limit RESTS: back from the limit, never past it. A buy: the largest grid price at most the
 * limit. A sell: the smallest at least the limit. Null: the grid has no such price.
 */
export function restsAt(limit: Ratio, side: Side): Price | null {
    const { quote: q, base: b } = limit;
    if (q <= 0n || b <= 0n) return null;
    // m = limit / 2^x, down or up
    const at = (x: number, up: boolean): bigint => {
        const num = x >= 0 ? q : q << BigInt(-x), den = x >= 0 ? b << BigInt(x) : b; // prettier-ignore
        return up ? ceilDiv(num, den) : num / den;
    };
    let x = bits(q) - bits(b) - GRID_BITS;
    let m = at(x, false);
    while (m > BigInt(M_MAX)) m = at(++x, false);
    while (m < BigInt(M_MIN)) m = at(--x, false);
    if (side === "SELL") {
        m = at(x, true);
        if (m > BigInt(M_MAX)) { m = BigInt(M_MIN); x++; } // prettier-ignore
    }
    return x < X_MIN || x > X_MAX ? null : { m: Number(m), x };
}

/** The smallest order at a resting price: one grid position, in base atoms (and never under one atom). */
export const minimumBase = (p: Price, basePrecision: number): Quantity => {
    const v = ceilDiv(pow10(basePrecision), BigInt(p.m));
    return v > 1n ? v : 1n;
};
/** `base` atoms at a grid price, in quote atoms, rounded down / up. */
export const quoteFloor = (base: Quantity, p: Price): Quantity => (p.x >= 0 ? (base * BigInt(p.m)) << BigInt(p.x) : (base * BigInt(p.m)) >> BigInt(-p.x));
export const quoteCeil = (base: Quantity, p: Price): Quantity => (p.x >= 0 ? (base * BigInt(p.m)) << BigInt(p.x) : ceilDiv(base * BigInt(p.m), 1n << BigInt(-p.x)));
/** Quote atoms at a grid price, in base atoms, rounded down. */
export const baseFloor = (quote: Quantity, p: Price): Quantity => (p.x >= 0 ? quote / (BigInt(p.m) << BigInt(p.x)) : (quote << BigInt(-p.x)) / BigInt(p.m));
/** The same rounded up: the base that buys ALL of a bid's quote atoms. */
export const baseCeil = (quote: Quantity, p: Price): Quantity => (p.x >= 0 ? ceilDiv(quote, BigInt(p.m) << BigInt(p.x)) : ceilDiv(quote << BigInt(-p.x), BigInt(p.m)));
/**
 * The least a market order may hand over, its fee included, in atoms of the token it pays with: the service's
 * configured figure, never under one atom and never over one whole token (a token of few decimals is not held to more).
 */
export const leastTake = (figure: Quantity, precision: number): Quantity => {
    const whole = pow10(precision), least = figure > 1n ? figure : 1n; // prettier-ignore
    return least < whole ? least : whole;
};
/** An order of `base` atoms resting at `p` is under the minimum (or cannot be said in quote atoms at all). */
export const tooSmall = (base: Quantity, p: Price, basePrecision: number): boolean => base < minimumBase(p, basePrecision) || quoteFloor(base, p) === 0n;

/**
 * How far ONE order reaches now: the price of the `maxLevels`-th occupied level of the side it takes (best first).
 * Null: fewer levels hold orders, so nothing stops it short.
 */
export const reach = (levels: Level[], maxLevels: number): Price | null => {
    const held = levels.filter((l) => l.remaining > 0n);
    return maxLevels > 0 && held.length >= maxLevels ? held[maxLevels - 1].price : null;
};
/** A worst price typed past the reach is set back to it. `side`: the order's. */
export function withinReach(worst: Ratio, to: Price | null, side: Side): { worst: Ratio; setBack: boolean } {
    if (!to) return { worst, setBack: false };
    const edge = gridRatio(to), past = side === "BUY" ? compare(worst, edge) > 0 : compare(worst, edge) < 0; // prettier-ignore
    return past ? { worst: edge, setBack: true } : { worst, setBack: false };
}

/** A stop's test against the POOL's price (its reserves), exactly (plugin.schema): a SELL stop fires at or below its trigger, a BUY stop at or above. */
export const stopReached = (pool: Pair, side: Side, trigger: Ratio): boolean =>
    side === "SELL" ? pool.quote * trigger.base <= pool.base * trigger.quote : pool.quote * trigger.base >= pool.base * trigger.quote;
