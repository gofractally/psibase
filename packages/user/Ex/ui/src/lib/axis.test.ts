// The times under the price chart never stand over one another.
import { describe, expect, it } from "vitest";

import { TIME_ROOM, priceWritten, timeAt, timeTicks } from "./axis";

describe("the times under the price chart", () => {
    it("a chart of two or three candles has one time, its newest candle's, standing whole at the left edge", () => {
        expect([1, 2, 3].map((n) => timeTicks(n, 11, 7))).toEqual([[0], [1], [2]]);
        expect([1, 2, 3].map((n) => timeTicks(n, 8, 4))).toEqual([[0], [1], [2]]);
        // (the candle's own middle is 5.5, 16.5 and 27.5 px in: a time that is 56 px wide is drawn no nearer the edge than 28)
        expect([0, 1, 2, 3].map((i) => timeAt(i, 11))).toEqual([28, 28, 28, 38.5]);
        expect(timeTicks(0, 11, 7)).toEqual([]);
    });
    it("however many candles: no two times nearer than one is wide, the first whole at the left edge, each under a candle there is, and no more than a full chart has room for", () => {
        for (const [slot, most] of [[11, 7], [8, 4]] as const) {
            for (let n = 1; n <= 160; n++) {
                const ticks = timeTicks(n, slot, most), at = ticks.map((i) => timeAt(i, slot)); // prettier-ignore
                const near = at.slice(1).map((x, k) => x - at[k]);
                const wrong = [ticks.length < 1, ticks.some((i) => i < 0 || i >= n || !Number.isInteger(i)), near.some((d) => d < TIME_ROOM), at[0] < TIME_ROOM / 2, ticks.length > most + 1];
                expect([slot, n, ...wrong]).toEqual([slot, n, false, false, false, false, false]);
            }
        }
    });
    it("a full chart keeps the times it had: every so many candles, counted from half that in", () => {
        // (120 candles of 11 px, seven times across: every 18th; 40 candles of 8 px, four across: every 10th)
        expect(timeTicks(120, 11, 7)).toEqual([9, 27, 45, 63, 81, 99, 117]);
        expect(timeTicks(40, 8, 4)).toEqual([5, 15, 25, 35]);
        // (twelve candles: a time is six slots wide, so two)
        expect(timeTicks(12, 11, 7)).toEqual([3, 9]);
    });
});

// The axis price the last price's tag would cover gives way.
describe("the prices at the right of the price chart, and the tag of the last price", () => {
    it("a price the tag would cover or stand against is not written, over the tag as under it; one with two pixels of air is", () => {
        // (the tag is 18 high and a price 13: with their middles 15.5 apart they touch)
        const apart = (d: number) => [priceWritten(200 + d, 200), priceWritten(200 - d, 200)];
        expect([0, 5, 9, 11, 15.5, 16.5, 17, 17.4].map(apart)).toEqual(Array(8).fill([false, false]));
        expect([17.5, 18, 30, 45, 200].map(apart)).toEqual(Array(5).fill([true, true]));
    });
    it("of five grid lines the tag takes one price where it stands at a line or near one, and none where it stands between two", () => {
        // (five lines 45 apart, as a chart in a 1280 by 800 window has them)
        const lines = [151, 196, 241, 286, 331], written = (tag: number) => lines.map((y) => priceWritten(y, tag)); // prettier-ignore
        expect(written(241)).toEqual([true, true, false, true, true]);
        expect(written(230)).toEqual([true, true, false, true, true]);
        expect(written(252)).toEqual([true, true, false, true, true]);
        expect(written(218.5)).toEqual([true, true, true, true, true]);
        expect(written(151)).toEqual([false, true, true, true, true]);
        expect(written(331)).toEqual([true, true, true, true, false]);
    });
});
