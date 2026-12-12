// The measurements the owner asked for: what the MAIN THREAD does for an
// event. Run in the page over the mock (`window.perf(...)`), against the
// page's own store and its own lists, with SYNTHETIC deltas of the shape
// the plugin emits (the mock service cannot make 100,000 orders in
// reasonable time; the handler does not know the difference).
//
// One "event" here is one changed row of a `block` delta: a level's new
// remaining, or one of the user's orders with its new remaining and
// claimable. A block of N events is one delta of N rows (half levels, half
// orders), given to `Store.applyDelta` (the handler: marked with the
// Performance API as `trade:apply`) and then drawn by ONE `flush` (what
// the animation frame runs: `trade:flush`).
import type { DepthChart } from "../components/depth-chart";
import type { PriceChart } from "../components/price-chart";
import { Series } from "../lib/candles";
import type { Candle, Delta, Entered, Level, Mine, Order } from "../lib/plugin";
import { Store } from "../lib/store";
import { writes } from "../lib/vlist";

export type Measured = {
    held: number;
    events: number;
    /** Microseconds for the handler, for one block (the mean of the runs: the clock's step is coarser than one block) and for each event of it. */
    applyBlockUs: number;
    applyEventUs: number;
    /** Microseconds for the one render that follows a block. */
    flushUs: number;
    /** List rows drawn again and text nodes actually written, for one block. */
    rowsDrawn: number;
    textWrites: number;
    /** With every tenth event a level that comes or goes (positions move): the same figures. */
    movingApplyBlockUs: number;
    movingFlushUs: number;
    movingTextWrites: number;
};

const level = (i: number, side: number, remaining: number, gone = false): Level => {
    // Distinct prices: bids below, asks above; i spreads over m and x.
    const m = 512 + (i % 512);
    const x = (side === 0 ? -4 : 0) - (side === 0 ? Math.floor(i / 512) : -Math.floor(i / 512));
    return { market: 1, side, m, x: Math.max(-64, Math.min(64, x)), generation: 0, remaining: String(remaining), gone };
};
const order = (id: number, remaining: number, claimable: number): Order => ({ id, market: 1, side: id & 1, m: 512 + (id % 512), x: -3, generation: 0, taken: "0", remaining: String(remaining), claimable: String(claimable), closed: false, gone: false });

/** Fills the page's store with `held` levels (half each side, at most what the grid has) and `held` orders. */
export const fill = (held: number) => {
    const store = Store.last!;
    const perSide = Math.min(Math.ceil(held / 2), 512 * 60);
    const bids: Level[] = [];
    const asks: Level[] = [];
    for (let i = 0; i < perSide; i++) {
        bids.push(level(i, 0, 1_000_000 + i));
        asks.push(level(i, 1, 1_000_000 + i));
    }
    const entered: Entered = {
        block: 1,
        markets: [{ id: 1, base: 1, quote: 2, pool_base: "1000000000", pool_quote: "100000000000", shares: "1000000000", fee_base: "0", fee_quote: "0", bid_m: 0, bid_x: 0, bid_known: false, ask_m: 0, ask_x: 0, ask_known: false }],
        more_markets: false,
        market: 1,
        tokens: [
            { id: 1, precision: 4, label: "PSI", known: true },
            { id: 2, precision: 4, label: "USD", known: true },
        ],
        bids,
        more_bids: false,
        asks,
        more_asks: false,
        trades: [],
    };
    const orders: Order[] = [];
    for (let id = 1; id <= held; id++) orders.push(order(id, 5_000_000 + id, id));
    const mine: Mine = { block: 1, user: "alice", market: 1, balances: [{ token: 1, amount: "1" }], shares: [], orders, more_orders: false, tokens: [], all_orders: false, collects: false };
    store.setEntered(entered);
    store.setMine(mine);
    store.flush();
    return { perSide, orders: held };
};

/** One block of `events` rows; `moving`: every tenth row is a level that comes or goes. */
const block = (n: number, events: number, held: { perSide: number; orders: number }, moving: boolean, state: { extra: number }): Delta => {
    const delta: Delta = { block: 2 + n, time: 0, markets: [], levels: [], trades: [], balances: [], shares: [], orders: [], activity: [] };
    for (let e = 0; e < events; e++) {
        const pick = (n * 7919 + e * 104729) >>> 0;
        if (e % 2 === 0) {
            if (moving && e % 10 === 0) {
                // A level past the held ones comes in one block and goes in the next.
                const coming = state.extra % 2 === 0;
                delta.levels.push({ market: 1, side: 1, m: 1023, x: 64, generation: 0, remaining: "77", gone: !coming });
                state.extra += 1;
            } else {
                // Most changes are near the top of the book, where the page is looking.
                const i = e % 4 === 0 ? pick % Math.min(8, held.perSide) : pick % held.perSide;
                delta.levels.push(level(i, e % 4 === 0 ? 0 : 1, 2_000_000 + ((pick >> 3) % 1_000_000)));
            }
        } else {
            const id = e % 4 === 1 ? held.orders - (pick % Math.min(5, held.orders)) : 1 + (pick % held.orders);
            delta.orders.push(order(id, 4_000_000 + (pick % 1000), pick % 5000));
        }
    }
    return delta;
};

const run = (events: number, held: { perSide: number; orders: number }, moving: boolean, runs: number) => {
    const store = Store.last!;
    const state = { extra: 0 };
    const deltas = Array.from({ length: runs }, (_, n) => block(n, events, held, moving, state));
    const apply: number[] = [];
    const flush: number[] = [];
    const before = { ...writes };
    for (const delta of deltas) {
        performance.mark("trade:apply:start");
        const a = performance.now();
        store.applyDelta(delta);
        const b = performance.now();
        performance.mark("trade:apply:end");
        store.flush();
        const c = performance.now();
        performance.measure("trade:apply", "trade:apply:start", "trade:apply:end");
        apply.push(b - a);
        flush.push(c - b);
    }
    // The clock ticks in steps of 5 to 100 microseconds, coarser than most blocks: a block's time is the mean over the runs.
    const mean = (v: number[]) => v.reduce((x, y) => x + y, 0) / v.length;
    return { applyMs: mean(apply), flushMs: mean(flush), rows: (writes.rows - before.rows) / runs, text: (writes.text - before.text) / runs };
};

/** The table: for each size of what is held and each size of block. */
export const measure = (sizes = [10, 1000, 100000], blocks = [1, 10, 100, 1000]): Measured[] => {
    const store = Store.last!;
    // Frames are taken by hand here, so that a block and its render are timed apart.
    const frame = store.frame;
    store.frame = () => undefined;
    const out: Measured[] = [];
    for (const size of sizes) {
        const held = fill(size);
        for (const events of blocks) {
            const runs = events >= 1000 ? 40 : events >= 100 ? 200 : 2000;
            run(events, held, false, Math.min(runs, 50));
            const still = run(events, held, false, runs);
            const moving = run(events, held, true, runs);
            const us = (ms: number) => Math.round(ms * 1000 * 100) / 100;
            out.push({
                held: size,
                events,
                applyBlockUs: us(still.applyMs),
                applyEventUs: us(still.applyMs / events),
                flushUs: us(still.flushMs),
                rowsDrawn: Math.round(still.rows * 10) / 10,
                textWrites: Math.round(still.text * 10) / 10,
                movingApplyBlockUs: us(moving.applyMs),
                movingFlushUs: us(moving.flushMs),
                movingTextWrites: Math.round(moving.text * 10) / 10,
            });
        }
    }
    store.frame = frame;
    return out;
};

// ---- the charts ----
// One drawing of a chart is what a frame costs when something it shows
// changed. Timed here by calling the chart's own `paint` (what the frame
// calls) many times over; the mean is given (the clock's step is coarser
// than one drawing).
export type ChartMeasured = { chart: string; held: number; window: string; drawUs: number; note: string };

const timed = (runs: number, once: () => void): number => {
    for (let i = 0; i < Math.min(20, runs); i++) once();
    const a = performance.now();
    for (let i = 0; i < runs; i++) once();
    return Math.round(((performance.now() - a) / runs) * 1000 * 10) / 10;
};

export const measureCharts = (levels = [100, 5000], candles = [200, 2000]): ChartMeasured[] => {
    const store = Store.last!;
    const frame = store.frame;
    store.frame = () => undefined;
    const out: ChartMeasured[] = [];
    const depth = (document.querySelector("#depth-chart") as (HTMLCanvasElement & { chart?: DepthChart }) | null)?.chart;
    // (Only the chart that is on screen: one that is not is never drawn, so there is nothing to time.)
    if (depth?.visible) {
        const was = depth.percent;
        for (const held of levels) {
            fill(held);
            for (const percent of [0, 25]) {
                depth.percent = percent;
                const window = percent === 0 ? "all held" : `±${percent}%`;
                out.push({ chart: "depth", held, window, note: "every level changed: both sides added up again, then drawn", drawUs: timed(200, () => (depth.invalidate(), depth.paint())) });
                out.push({ chart: "depth", held, window, note: "drawn again only (the pointer moved, or the pool changed)", drawUs: timed(200, () => ((depth.dirty = true), depth.paint())) });
            }
        }
        depth.percent = was;
    }
    const price = (document.querySelector("#price-chart") as (HTMLCanvasElement & { chart?: PriceChart }) | null)?.chart;
    if (price?.visible) {
        const kept = store.series;
        const [count, skip] = [price.count, price.skip];
        for (const held of candles) {
            const series = (store.series = new Series(1, 60));
            const rows: Candle[] = [];
            const end = Math.floor(Date.now() / 60000) * 60;
            for (let i = 0; i < held; i++) {
                const p = 1000 + Math.round(Math.sin(i * 0.21) * 40) + (i % 7);
                rows.push({ start: end - i * 60 - (i > held / 2 ? 7200 : 0), open_quote: `${p * 1000}`, open_base: "1000", high_quote: `${(p + 9) * 1000}`, high_base: "1000", low_quote: `${(p - 8) * 1000}`, low_base: "1000", close_quote: `${(p + (i % 3) - 1) * 1000}`, close_base: "1000", volume_base: `${50_000 + ((i * 37) % 90) * 1000}`, volume_quote: "1", trades: 3 });
            }
            series.takeNewest(rows, "", [], end);
            for (const n of [60, 100]) {
                price.count = n;
                price.skip = 0;
                out.push({ chart: "price", held, window: `${n} candles on screen`, note: "drawn again (a trade was folded, or the pointer moved)", drawUs: timed(300, () => ((price.dirty = true), price.paint())) });
            }
            price.all = true;
            out.push({ chart: "price", held, window: `all ${held} on screen (not offered: the page shows at most 100)`, note: "drawn again", drawUs: timed(100, () => ((price.dirty = true), price.paint())) });
            price.all = false;
            // One `traded` event: the handler's whole work for it (the trade into the list, and folded into the newest candle).
            let n = 0;
            const one = (): Delta => ({ block: 10 + n, time: 0, markets: [], levels: [], trades: [{ market: 1, side: n & 1, base: `${10_000 + (n % 50)}`, quote: `${10_000_000 + (n++ % 977) * 100}`, fee: "10", pool_base: "0", legs: 1, block: 10 + n, time: 0 }], balances: [], shares: [], orders: [], activity: [] });
            out.push({ chart: "price", held, window: "-", note: "ONE traded event applied by the handler: listed and folded into the newest candle (no drawing)", drawUs: timed(20000, () => store.applyDelta(one())) });
            store.series = null;
            out.push({ chart: "price", held, window: "-", note: "the same event with no candles watched (the trade listed only): the fold is the difference", drawUs: timed(20000, () => store.applyDelta(one())) });
        }
        store.series = kept;
        [price.count, price.skip] = [count, skip];
        price.dirty = true;
    }
    store.frame = frame;
    return out;
};
