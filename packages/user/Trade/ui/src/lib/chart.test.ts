import { describe, expect, it } from "vitest";

import { axisWords, placeLabels, priceRange } from "./chart";

describe("the price axis", () => {
    it("with ONE candle (or a flat price) is wide enough for short figures", () => {
        const { low, high } = priceRange(0.985481, 0.985481);
        expect(high - low).toBeGreaterThan(0.985481 * 0.0039);
        const figures = [0, 0.25, 0.5, 0.75, 1].map((f) => axisWords(low + (high - low) * f, high - low));
        // Five different figures, none longer than seven characters: nothing to cut at the left edge.
        expect(new Set(figures).size).toBe(5);
        for (const f of figures) expect(f.length).toBeLessThanOrEqual(7);
    });
    it("with a real range keeps the old page's air above and below", () => {
        const { low, high } = priceRange(100, 110);
        expect([low, high]).toEqual([98.8, 111.2]);
    });
});

describe("labels that would print over each other", () => {
    const width = 30;
    it("one candle: one label, inside the chart", () => {
        expect(placeLabels([{ x: 595, width }], 54, 600)).toEqual([{ index: 0, x: 570 }]);
    });
    it("two adjacent candles at the right edge: only the first claim (the newest) is printed", () => {
        // 60 slots of 9 px: the two newest candles are 9 px apart, their labels 30 px wide.
        expect(placeLabels([{ x: 595, width }, { x: 586, width }], 54, 600)).toEqual([{ index: 0, x: 570 }]);
    });
    it("labels that are clear of each other are all printed, each moved inside the edges", () => {
        expect(placeLabels([{ x: 595, width }, { x: 58, width }, { x: 320, width }], 54, 600)).toEqual([
            { index: 0, x: 570 },
            { index: 1, x: 54 },
            { index: 2, x: 305 },
        ]);
    });
    it("a label nearer than the gap to one kept is left out, on either side", () => {
        expect(placeLabels([{ x: 300, width }, { x: 335, width }, { x: 265, width }, { x: 340, width }], 0, 600).map((l) => l.index)).toEqual([0, 3]);
    });
});
