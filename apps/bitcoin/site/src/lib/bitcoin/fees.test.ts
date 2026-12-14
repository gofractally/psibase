import { describe, expect, it } from "vitest";

import { MIN_FEE_RATE, feeTiers, formatRate, parseRate, rateOf, wholeRate } from "./fees";

describe("fee rates", () => {
    it("parses and prints sat/vB", () => {
        expect(parseRate("12")).toBe(12_000n);
        expect(parseRate("1.5")).toBe(1500n);
        expect(parseRate(".25")).toBe(250n);
        expect(parseRate("1.2345")).toBeNull();
        expect(parseRate("abc")).toBeNull();
        expect(parseRate("")).toBeNull();
        expect(formatRate(12_000n)).toBe("12");
        expect(formatRate(1500n)).toBe("1.5");
        expect(formatRate(1001n)).toBe("1.001");
        expect(rateOf(212n, 141)).toBe(1503n);
    });

    it("builds at the next whole sat/vB", () => {
        expect(wholeRate(1000n)).toBe(1000n);
        expect(wholeRate(1001n)).toBe(2000n);
        expect(wholeRate(1500n)).toBe(2000n);
        expect(wholeRate(12_000n)).toBe(12_000n);
    });

    it("makes three ordered tiers in whole sat/vB with a floor of 1", () => {
        const tiers = feeTiers({ "1": 25.3, "2": 20, "3": 12.001, "6": 4, "144": 1 });
        expect(tiers.map((t) => [t.id, t.rate])).toEqual([
            ["fast", 26_000n],
            ["normal", 13_000n],
            ["economy", 4000n],
        ]);
        // Quiet mempool: servers report below the relay floor.
        expect(feeTiers({ "1": 0.5, "3": 0.2, "6": 0.1 }).map((t) => t.rate)).toEqual(
            [MIN_FEE_RATE, MIN_FEE_RATE, MIN_FEE_RATE],
        );
        // Missing targets fall to the next one out; no estimates at all, the floor.
        expect(feeTiers({ "2": 9, "25": 3 }).map((t) => t.rate)).toEqual([
            9000n,
            3000n,
            3000n,
        ]);
        expect(feeTiers({}).map((t) => t.rate)).toEqual([1000n, 1000n, 1000n]);
        // A slower tier is never dearer than a faster one.
        expect(feeTiers({ "1": 5, "3": 8, "6": 2 }).map((t) => t.rate)).toEqual([
            5000n,
            5000n,
            2000n,
        ]);
    });
});
