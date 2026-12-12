// Candles: the standard's Amendment 11, C1 and C3, in exact integers.
//
// A trade's price is the rational quote / base of its whole `traded`
// record. Two prices are compared by cross-multiplication, never by
// division. A candle keeps, for open, high, low and close, the (quote,
// base) pair of the trade that set it; on equal prices the EARLIER trade
// keeps high and low. `start` is the trade's block time in whole seconds
// rounded down to a multiple of the interval. A candle with no trade
// does not exist. The volumes hold at the u64 maximum and the count at
// the u32 maximum (note 1 to the amendment).
//
// `foldTrade` is that rule, once: the page folds each `traded` event
// with it (C3), and the mock of the service keeps its candles with it.
//
// WHERE THE FOLD RUNS, AND WHY HERE: in the page's store, not in the
// client plugin (which derives an order's remaining and claimable). The
// rule needs a clock and the plugin has none (no block time reaches it:
// SPEC-PROBLEMS P18), and the work is two comparisons and three sums for
// a `traded` event of the open market: a few BigInt operations, measured
// in src/mock/perf.ts. Nothing is drawn by it: the chart is marked.
import type { Candle as WireCandle, Trade } from "./plugin";

/** Amendment 13, F1: six series. A build from before it has the last four, and answers `bad interval` for 5 and 15. */
export const INTERVALS = [5, 15, 60, 300, 3600, 86400] as const;
export const SHORT_INTERVALS: readonly number[] = [5, 15];
export type Interval = (typeof INTERVALS)[number];
export const INTERVAL_WORDS: Record<number, string> = { 5: "5 s", 15: "15 s", 60: "1 m", 300: "5 m", 3600: "1 h", 86400: "1 d" };

const U64 = (1n << 64n) - 1n;
const U32 = 4294967295;

export type Candle = {
    /** Seconds since 1970, a multiple of the interval. */
    start: number;
    openQuote: bigint;
    openBase: bigint;
    highQuote: bigint;
    highBase: bigint;
    lowQuote: bigint;
    lowBase: bigint;
    closeQuote: bigint;
    closeBase: bigint;
    volumeBase: bigint;
    volumeQuote: bigint;
    trades: number;
    /** For the drawing only: the four prices in quote atoms for a base atom, and the base volume. */
    o: number;
    h: number;
    l: number;
    c: number;
    v: number;
};

const ratio = (quote: bigint, base: bigint): number => (base === 0n ? 0 : Number(quote) / Number(base));

/** The floats a candle is drawn from, from its exact figures. */
const drawn = (c: Candle): Candle => {
    c.o = ratio(c.openQuote, c.openBase);
    c.h = ratio(c.highQuote, c.highBase);
    c.l = ratio(c.lowQuote, c.lowBase);
    c.c = ratio(c.closeQuote, c.closeBase);
    c.v = Number(c.volumeBase);
    return c;
};

export const candleOf = (w: WireCandle): Candle =>
    drawn({
        start: Number(w.start),
        openQuote: BigInt(w.open_quote),
        openBase: BigInt(w.open_base),
        highQuote: BigInt(w.high_quote),
        highBase: BigInt(w.high_base),
        lowQuote: BigInt(w.low_quote),
        lowBase: BigInt(w.low_base),
        closeQuote: BigInt(w.close_quote),
        closeBase: BigInt(w.close_base),
        volumeBase: BigInt(w.volume_base),
        volumeQuote: BigInt(w.volume_quote),
        trades: Number(w.trades),
        o: 0,
        h: 0,
        l: 0,
        c: 0,
        v: 0,
    });

/** The start of the candle a block time (whole seconds) falls in: rounded down; a time ON a boundary starts the new candle. */
export const startOf = (seconds: number, interval: number): number => seconds - (seconds % interval);

/**
 * One trade into the candles (ascending by start), by C1. `seconds`: the
 * trade's block time. Returns the index of the candle it went to, or -1
 * for a record that is not a trade (no base).
 */
export const foldTrade = (rows: Candle[], interval: number, seconds: number, base: bigint, quote: bigint): number => {
    if (base <= 0n) return -1;
    const start = startOf(seconds, interval);
    // The newest candle almost always; else where it belongs.
    let at = rows.length - 1;
    if (at < 0 || rows[at].start !== start) {
        let low = 0;
        let high = rows.length;
        while (low < high) {
            const mid = (low + high) >> 1;
            if (rows[mid].start < start) low = mid + 1;
            else high = mid;
        }
        at = low;
        if (at === rows.length || rows[at].start !== start) {
            const p = ratio(quote, base);
            rows.splice(at, 0, { start, openQuote: quote, openBase: base, highQuote: quote, highBase: base, lowQuote: quote, lowBase: base, closeQuote: quote, closeBase: base, volumeBase: base, volumeQuote: quote, trades: 1, o: p, h: p, l: p, c: p, v: Number(base) });
            return at;
        }
    }
    const c = rows[at];
    // quote / base against the candle's high and low, cross-multiplied; an equal price changes neither.
    if (quote * c.highBase > c.highQuote * base) {
        c.highQuote = quote;
        c.highBase = base;
    } else if (quote * c.lowBase < c.lowQuote * base) {
        c.lowQuote = quote;
        c.lowBase = base;
    }
    c.closeQuote = quote;
    c.closeBase = base;
    c.volumeBase = c.volumeBase + base > U64 ? U64 : c.volumeBase + base;
    c.volumeQuote = c.volumeQuote + quote > U64 ? U64 : c.volumeQuote + quote;
    if (c.trades < U32) c.trades += 1;
    drawn(c);
    return at;
};

/** The most candles the page holds of one series; older ones are asked for again when the chart goes back to them. */
export const MOST_CANDLES = 2000;

/** What the page holds of one market's candles at one interval. */
export class Series {
    /** Ascending by start. */
    rows: Candle[] = [];
    /** The cursor for the page of older candles; "": there are none. */
    older = "";
    /** "loading" until the first answer; "none": the service has no `candles` query; else the problem in words. */
    state: "loading" | "ready" | "none" | "problem" = "loading";
    problem = "";
    loadingOlder = false;
    /** Trades folded since the last answer of the newest candles: whether there is anything to check at a boundary. */
    folded = 0;
    /** One more whenever the rows change: what a drawing is of. */
    version = 0;
    private static warned = false;

    constructor(
        readonly market: number,
        readonly interval: number,
    ) {}

    /**
     * A `traded` event of this market at `seconds`: its block's time (`exact`), or this device's clock where the
     * host says no block time (SPEC-PROBLEMS P18). Only a fold that is not exact is counted for the check after
     * a boundary.
     */
    fold(trade: Trade, seconds: number, exact = false) {
        if (foldTrade(this.rows, this.interval, seconds, BigInt(trade.base), BigInt(trade.quote)) < 0) {
            // (Note 3 to the amendment: a `traded` record always has base >= 1. One without is the service's fault: nothing is shown for it, and it is said once.)
            if (!Series.warned) console.warn("trade: a traded record with no base was not put in the candles (a fault of the service)");
            Series.warned = true;
            return;
        }
        if (!exact) this.folded += 1;
        this.version += 1;
    }

    /**
     * An answer of the NEWEST candles (the first page, or the two asked
     * again after a boundary). The service's figures replace what is held
     * for the same starts. `pending`: the newest trades that came by
     * events and are not in the answer yet (the index trails the events
     * by a block: C3), newest first, each with the time it arrived; they
     * are folded onto the answer (SPEC-PROBLEMS P19, 6).
     */
    takeNewest(rows: WireCandle[], older: string | null, pending: Trade[], now: number, skew = 0) {
        // The answer is the newest candles there are: from its oldest on, a candle it does not have does not exist
        // in the index. What is held from there on goes (a trade this device's clock put a second too late or too
        // early made a candle the service does not have), and the answer and the pending trades stand in its place.
        let oldest = Infinity;
        for (const w of rows) if (Number(w.start) < oldest) oldest = Number(w.start);
        if (rows.length === 0) oldest = -Infinity;
        let from = this.rows.length;
        while (from > 0 && this.rows[from - 1].start >= oldest) from -= 1;
        this.rows.length = from;
        for (let i = rows.length - 1; i >= 0; i--) this.rows.push(candleOf(rows[i]));
        // (A pending trade with its block's time: at that time. One that waits for it: not here, the store folds it
        // when the time comes. Any other: when it arrived, by this device's clock set right by `skew`.)
        for (let i = pending.length - 1; i >= 0; i--) {
            const t = pending[i];
            if (t.waiting) continue;
            foldTrade(this.rows, this.interval, t.time || Math.floor((t.at !== undefined ? t.at + skew : now * 1000) / 1000), BigInt(t.base), BigInt(t.quote));
        }
        if (older !== null) this.older = older;
        this.state = "ready";
        this.folded = 0;
        this.version += 1;
    }

    /** A page of older candles. */
    takeOlder(rows: WireCandle[], older: string) {
        for (const w of rows) this.put(candleOf(w));
        this.older = this.rows.length >= MOST_CANDLES ? "" : older;
        this.loadingOlder = false;
        this.version += 1;
    }

    private index(start: number): number {
        let low = 0;
        let high = this.rows.length;
        while (low < high) {
            const mid = (low + high) >> 1;
            if (this.rows[mid].start < start) low = mid + 1;
            else high = mid;
        }
        return low;
    }
    private put(c: Candle) {
        const at = this.index(c.start);
        if (at < this.rows.length && this.rows[at].start === c.start) this.rows[at] = c;
        else this.rows.splice(at, 0, c);
    }
}

/** A candle's time as the axis says it: the device's local time; a day candle by its UTC date. */
export const timeWords = (start: number, interval: number, withDay: boolean): string => {
    const d = new Date(start * 1000);
    const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    if (interval >= 86400) return `${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]}`;
    const two = (n: number) => (n < 10 ? `0${n}` : String(n));
    const time = `${two(d.getHours())}:${two(d.getMinutes())}`;
    return withDay ? `${d.getDate()} ${MONTHS[d.getMonth()]} ${time}` : time;
};
