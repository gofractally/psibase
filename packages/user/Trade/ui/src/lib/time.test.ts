// Amendment 12: a listed trade's and a history entry's `time` (D1), and a
// `traded` event folded by its BLOCK's time where the host says one (D3).
import { describe, expect, it } from "vitest";

import { momentWords, timeWords } from "../components/lists";
import { MockPlugin } from "../mock/plugin";
import { MockService } from "../mock/service";
import { Series } from "./candles";
import { Store } from "./store";

const DAY = 86400;

/** A market, a deep pool, a taker; the service's clock is `at.now` (seconds). */
const chain = (start: number) => {
    const s = new MockService();
    const at = { now: start };
    s.clock = () => at.now;
    for (const who of ["alice", "carol"]) {
        s.fund(who, 1, 10n ** 16n);
        s.fund(who, 2, 10n ** 18n);
        s.deposit(who, 1, 10n ** 15n);
        s.deposit(who, 2, 10n ** 16n);
    }
    s.create("alice", 1, 2, 1_000_000_000n, 100_000_000_000n);
    return { s, at };
};

/** The page's store over the mock plugin, as use-trade.ts wires it; this device's clock is `wrongBy` seconds off the chain's. */
const page = async (s: MockService, at: { now: number }, wrongBy: number, set: (plugin: MockPlugin) => void = () => undefined) => {
    const plugin = new MockPlugin(s);
    set(plugin);
    const store = new Store();
    store.frame = () => undefined;
    store.clock = () => (at.now + wrongBy) * 1000;
    plugin.on("block", ({ delta }) => store.applyDelta(delta));
    store.setEntered(await plugin.call("enter", { market: 1 }));
    return { plugin, store };
};

const answered = (s: MockService, interval: number) => s.candles(1, interval, 100).edges.map((e) => e.node);
const held = (series: Series) =>
    [...series.rows].reverse().map((c) => ({
        start: c.start,
        openQuote: `${c.openQuote}`,
        openBase: `${c.openBase}`,
        highQuote: `${c.highQuote}`,
        highBase: `${c.highBase}`,
        lowQuote: `${c.lowQuote}`,
        lowBase: `${c.lowBase}`,
        closeQuote: `${c.closeQuote}`,
        closeBase: `${c.closeBase}`,
        volumeBase: `${c.volumeBase}`,
        volumeQuote: `${c.volumeQuote}`,
        trades: c.trades,
    }));

// 23:50:30 UTC of a day: the stream crosses minutes, five minutes, the hour and midnight, and two hours of nothing.
const START = 1_000_000_000 - (1_000_000_000 % DAY) + DAY - 570;
const STEPS = [0, 7, 23, 0, 30, 60, 1, 59, 120, 177, 3, 240, 61, 7200, 5, 55, 300, 3600, 1, DAY - 11, 11, 13];

describe("a traded event is folded by its block's time (Amendment 12, D3)", () => {
    for (const interval of [5, 15, 60, 300, 3600, 86400]) {
        it(`with block times given and this device's clock an hour wrong, the fold equals the service's candles (${interval} s)`, async () => {
            const { s, at } = chain(START);
            const { store } = await page(s, at, 3600);
            store.series = new Series(1, interval);
            store.series.state = "ready";
            // (The host has said one block's time before the first trade, as it does within a block of the page opening.)
            s.deposit("carol", 1, 1n);
            STEPS.forEach((step, i) => {
                at.now += step;
                s.take("carol", 1, i % 3 === 0 ? 1 : 0, BigInt(40_000 + ((i * 7919) % 13) * 21_000), null, false);
            });
            expect(held(store.series)).toEqual(answered(s, interval));
            expect(store.series.rows.length).toBeGreaterThan(2);
            // Every fold was exact: there is nothing to ask again after a boundary.
            expect(store.series.folded).toBe(0);
            expect(store.waiting.length).toBe(0);
            // And each trade in the list has its block's time, not this device's.
            const times = s.log.filter((t) => t.block > 0).map((t) => t.time);
            expect(store.trades.map((t) => t.time).reverse()).toEqual(times.slice(-store.trades.length));
        });
    }

    it("a trade waits out of the candles until its block's notice, and is in the list at once", async () => {
        const { s, at } = chain(START);
        const { plugin, store } = await page(s, at, 3600);
        store.series = new Series(1, 60);
        // The host's first notice has been heard (the market's creation came before the page): one more block says a time.
        s.deposit("carol", 1, 1n);
        expect(store.timed).toBe(true);
        // Now a trade whose block's notice is kept back.
        plugin.blockTimes = false;
        at.now += 61;
        s.take("carol", 1, 0, 50_000n, null, false);
        expect(store.trades.length).toBe(1);
        expect(store.trades[0].time).toBe(0);
        expect(store.trades[0].waiting).toBe(true);
        expect(store.series.rows.length).toBe(0);
        // Shown meanwhile at the chain's time of day, not this device's hour-wrong one.
        expect(timeWords(store.trades[0], store.clock(), store.skew)).toBe(momentWords(at.now * 1000, at.now * 1000));
        // Its block's notice: the block's time, in the list and in the fold.
        store.applyDelta({ block: s.block, time: at.now, markets: [], levels: [], trades: [], balances: [], shares: [], orders: [], activity: [] });
        expect(store.trades[0].time).toBe(at.now);
        expect(store.trades[0].waiting).toBe(false);
        expect(held(store.series)).toEqual(answered(s, 60));
        expect(store.series.folded).toBe(0);
    });

    it("a trade whose own block's notice never came is folded by the clock when a later block's does, and is checked after the boundary", async () => {
        const { s, at } = chain(START);
        const { plugin, store } = await page(s, at, 3600);
        store.series = new Series(1, 60);
        s.deposit("carol", 1, 1n);
        plugin.blockTimes = false;
        s.take("carol", 1, 0, 50_000n, null, false);
        expect(store.waiting.length).toBe(1);
        store.applyDelta({ block: s.block + 5, time: at.now + 5, markets: [], levels: [], trades: [], balances: [], shares: [], orders: [], activity: [] });
        expect(store.waiting.length).toBe(0);
        expect(store.trades[0].time).toBe(0);
        expect(store.series.rows.length).toBe(1);
        expect(store.series.folded).toBe(1);
    });

    it("an answer of the newest candles does not fold a waiting trade twice", async () => {
        const { s, at } = chain(START);
        const { plugin, store } = await page(s, at, 0);
        store.series = new Series(1, 60);
        s.deposit("carol", 1, 1n);
        plugin.blockTimes = false;
        s.take("carol", 1, 0, 50_000n, null, false);
        // The index has the trade already (the mock's index does not trail): the answer counts it, nothing is pending.
        store.takeNewestCandles(await plugin.call("candles", { market: 1, interval: 60, first: 100, after: "" }), true);
        expect(store.waiting.length).toBe(0);
        store.applyDelta({ block: s.block, time: at.now, markets: [], levels: [], trades: [], balances: [], shares: [], orders: [], activity: [] });
        expect(held(store.series)).toEqual(answered(s, 60));
        // The index trails by a block: the trade is pending and still waits; it is folded once, when its time comes.
        s.indexLag = 1;
        at.now += 60;
        s.take("carol", 1, 1, 60_000n, null, false);
        store.takeNewestCandles(await plugin.call("candles", { market: 1, interval: 60, first: 100, after: "" }), true);
        expect(store.waiting.length).toBe(1);
        store.applyDelta({ block: s.block, time: at.now, markets: [], levels: [], trades: [], balances: [], shares: [], orders: [], activity: [] });
        s.indexLag = 0;
        expect(held(store.series)).toEqual(answered(s, 60));
    });

    it("a host that says no block time: this device's clock, counted for the check after a boundary (as before)", async () => {
        const { s, at } = chain(START);
        const { store } = await page(s, at, 0, (plugin) => (plugin.blockTimes = false));
        store.series = new Series(1, 60);
        s.take("carol", 1, 0, 50_000n, null, false);
        expect(store.timed).toBe(false);
        expect(store.trades[0].time).toBe(0);
        expect(store.trades[0].at).toBe(at.now * 1000);
        expect(store.series.rows.length).toBe(1);
        expect(store.series.folded).toBe(1);
    });
});

describe("a listed trade's and a history entry's time (Amendment 12, D1)", () => {
    it("a build with `time`: the list and the history carry the block's time", async () => {
        const { s, at } = chain(START);
        s.take("carol", 1, 0, 50_000n, null, false);
        at.now += 100;
        const plugin = new MockPlugin(s);
        plugin.user = "carol";
        const entered = await plugin.call("enter", { market: 1 });
        expect(entered.trades.map((t) => t.time)).toEqual([START]);
        const history = await plugin.call("history", { market: 1, after: "" });
        expect(history.rows.map((a) => [a.kind, a.time])).toEqual([[8, START]]);
        expect(timeWords(entered.trades[0], at.now * 1000)).toBe(momentWords(START * 1000, at.now * 1000));
    });

    it("a build without it: the entries have no time and the list says what it said before", async () => {
        const { s } = chain(START);
        s.take("carol", 1, 0, 50_000n, null, false);
        const plugin = new MockPlugin(s);
        plugin.user = "carol";
        plugin.noTime = true;
        const entered = await plugin.call("enter", { market: 1 });
        expect(entered.trades[0].time).toBe(0);
        expect(timeWords(entered.trades[0], Date.now())).toBe("earlier");
        expect((await plugin.call("history", { market: 1, after: "" })).rows[0].time).toBe(0);
    });

    it("says the time of day, and the date when it is not today", () => {
        const noon = new Date(2026, 11, 12, 12, 0, 5).getTime();
        expect(momentWords(noon, noon + 3_600_000)).toBe("12:00:05");
        expect(momentWords(noon - DAY * 1000, noon)).toBe("11 Dec 12:00:05");
        expect(momentWords(new Date(2025, 0, 3, 9, 7, 0).getTime(), noon)).toBe("3 Jan 2025 09:07:00");
    });
});
