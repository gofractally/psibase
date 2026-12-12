import { describe, expect, it } from "vitest";

import { type Candle, Series, foldTrade, startOf } from "./candles";
import type { Candle as Wire, Trade } from "./plugin";

const trade = (base: string, quote: string, at?: number): Trade => ({ market: 1, side: 0, base, quote, fee: "0", pool_base: "0", legs: 1, block: 9, at });
const wire = (start: number, q: string, b: string, trades = 1): Wire => ({ start, open_quote: q, open_base: b, high_quote: q, high_base: b, low_quote: q, low_base: b, close_quote: q, close_base: b, volume_base: b, volume_quote: q, trades });
const pairs = (c: Candle) => [`${c.openQuote}/${c.openBase}`, `${c.highQuote}/${c.highBase}`, `${c.lowQuote}/${c.lowBase}`, `${c.closeQuote}/${c.closeBase}`];

describe("the fold of a trade into its candle (Amendment 11, C1)", () => {
    it("rounds the block time down to the interval; a time on a boundary starts the new candle", () => {
        expect(startOf(119, 60)).toBe(60);
        expect(startOf(120, 60)).toBe(120);
        expect(startOf(86399, 86400)).toBe(0);
        const rows: Candle[] = [];
        foldTrade(rows, 60, 119, 10n, 1000n);
        foldTrade(rows, 60, 120, 10n, 1010n);
        expect(rows.map((c) => c.start)).toEqual([60, 120]);
    });
    it("keeps the pair of the trade that set open, high, low and close", () => {
        const rows: Candle[] = [];
        foldTrade(rows, 60, 61, 10n, 1000n); // 100
        foldTrade(rows, 60, 62, 3n, 303n); // 101: the high
        foldTrade(rows, 60, 63, 7n, 693n); // 99: the low
        foldTrade(rows, 60, 64, 20n, 2010n); // 100.5: the close
        expect(pairs(rows[0])).toEqual(["1000/10", "303/3", "693/7", "2010/20"]);
        expect(rows[0].volumeBase).toBe(40n);
        expect(rows[0].volumeQuote).toBe(4006n);
        expect(rows[0].trades).toBe(4);
        expect([rows[0].o, rows[0].h, rows[0].l, rows[0].c]).toEqual([100, 101, 99, 100.5]);
    });
    it("compares by cross-multiplication: prices a float cannot tell apart are told apart", () => {
        const rows: Candle[] = [];
        // 2^62 / (2^62 - 1) and (2^62 + 1) / 2^62: both 1.0000000000000000002 as floats; the first is the higher.
        const big = 1n << 62n;
        foldTrade(rows, 60, 1, big, big + 1n);
        foldTrade(rows, 60, 2, big - 1n, big);
        expect(Number(big + 1n) / Number(big)).toBe(Number(big) / Number(big - 1n));
        expect(pairs(rows[0])[1]).toBe(`${big}/${big - 1n}`);
        expect(pairs(rows[0])[2]).toBe(`${big + 1n}/${big}`);
    });
    it("on equal prices the earlier trade keeps high and low", () => {
        const rows: Candle[] = [];
        foldTrade(rows, 60, 1, 10n, 1000n);
        foldTrade(rows, 60, 2, 20n, 2000n);
        expect(pairs(rows[0])).toEqual(["1000/10", "1000/10", "1000/10", "2000/20"]);
    });
    it("the volumes hold at the u64 maximum and the count at the u32 maximum", () => {
        const max = (1n << 64n) - 1n;
        const rows: Candle[] = [];
        foldTrade(rows, 60, 1, max - 5n, max - 5n);
        foldTrade(rows, 60, 2, 10n, 20n);
        expect(rows[0].volumeBase).toBe(max);
        expect(rows[0].volumeQuote).toBe(max);
        rows[0].trades = 4294967295;
        foldTrade(rows, 60, 3, 1n, 1n);
        expect(rows[0].trades).toBe(4294967295);
    });
    it("no empty candles: two hours without a trade are no candle; a record with no base is not a trade", () => {
        const rows: Candle[] = [];
        foldTrade(rows, 60, 60, 1n, 100n);
        foldTrade(rows, 60, 60 + 7200, 1n, 101n);
        expect(foldTrade(rows, 60, 60 + 7300, 0n, 5n)).toBe(-1);
        expect(rows.map((c) => c.start)).toEqual([60, 7260]);
    });
    it("a trade of an older interval goes to its own candle, kept in order", () => {
        const rows: Candle[] = [];
        foldTrade(rows, 60, 300, 1n, 100n);
        foldTrade(rows, 60, 100, 1n, 90n);
        foldTrade(rows, 60, 110, 1n, 95n);
        expect(rows.map((c) => [c.start, c.trades])).toEqual([[60, 2], [300, 1]]);
    });
});

describe("what the page holds of a series", () => {
    it("folds each traded event at the clock's second", () => {
        const s = new Series(1, 60);
        s.fold(trade("10", "1000"), 125);
        s.fold(trade("10", "1020"), 130);
        expect(s.rows).toHaveLength(1);
        expect(s.rows[0].start).toBe(120);
        expect(s.rows[0].c).toBe(102);
        expect(s.folded).toBe(2);
    });
    it("an answer replaces what was folded for the same candles; trades the index has not taken yet are folded onto it, none twice", () => {
        const s = new Series(1, 60);
        // Three trades came by events: two in the candle of 120, one in the candle of 180.
        const [a, b, c] = [trade("10", "1000", 125_000), trade("10", "1010", 130_000), trade("10", "1030", 181_000)];
        for (const t of [a, b, c]) s.fold(t, Math.floor(t.at! / 1000));
        // The index has the first two (it trails by a block); the newest is pending.
        const answered: Wire = { ...wire(120, "1000", "10", 2), high_quote: "1010", close_quote: "1010", volume_base: "20", volume_quote: "2010" };
        s.takeNewest([answered, wire(60, "990", "10")], "cursor", [c], 200);
        expect(s.rows.map((r) => [r.start, r.trades])).toEqual([[60, 1], [120, 2], [180, 1]]);
        expect(s.rows[2].c).toBe(103);
        expect(s.older).toBe("cursor");
        expect(s.folded).toBe(0);
        // The same answer when the index is two trades behind: both pending ones are folded again onto what it has.
        const one = wire(120, "1000", "10", 1);
        s.takeNewest([one], null, [c, b], 200);
        expect(s.rows.map((r) => [r.start, r.trades])).toEqual([[60, 1], [120, 2], [180, 1]]);
        expect(s.rows[1].h).toBe(101);
        expect(s.older).toBe("cursor");
    });
    it("the service's figures win where this device's clock put a trade in the wrong candle", () => {
        const s = new Series(1, 60);
        // The block was of second 119; the event arrived at second 120: folded into the new candle here.
        s.fold(trade("10", "1000", 120_100), 120);
        expect(s.rows.map((r) => r.start)).toEqual([120]);
        // After the boundary the newest two are asked again: the trade is in the candle of 60, and there is none of 120 yet.
        s.takeNewest([wire(60, "1000", "10")], null, [], 124);
        expect(s.rows.map((r) => [r.start, r.trades])).toEqual([[60, 1]]);
        // The other way (a slow clock put it in the old candle): the answer has it in the new one.
        s.fold(trade("10", "1010", 179_900), 179);
        s.takeNewest([wire(180, "1010", "10"), wire(60, "1000", "10")], null, [], 184);
        expect(s.rows.map((r) => [r.start, r.trades])).toEqual([[60, 1], [180, 1]]);
    });
    it("older pages are put before what is held", () => {
        const s = new Series(1, 60);
        s.takeNewest([wire(180, "1", "1"), wire(120, "1", "1")], "c1", [], 200);
        s.takeOlder([wire(60, "1", "1"), wire(0, "1", "1")], "");
        expect(s.rows.map((r) => r.start)).toEqual([0, 60, 120, 180]);
        expect(s.older).toBe("");
    });
});
