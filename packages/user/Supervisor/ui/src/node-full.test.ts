import { describe, expect, it } from "vitest";

import { CLOSE_NODE_FULL, fullWaitMs, nodeIsFull } from "./node-full";

describe("a node with no place for a socket", () => {
    it("says so with close code 1013, and with nothing else", () => {
        expect(CLOSE_NODE_FULL).toBe(1013);
        expect(nodeIsFull({ code: 1013 })).toBe(true);
        // A close as any other: gone away, a refused token, too slow.
        for (const code of [1000, 1001, 1006, 1008, 1011])
            expect(nodeIsFull({ code })).toBe(false);
        expect(nodeIsFull({})).toBe(false);
        // An error has no close event.
        expect(nodeIsFull(undefined)).toBe(false);
    });

    it("is asked again 30 to 60 seconds later, not all pages at once", () => {
        expect(fullWaitMs(0)).toBe(30_000);
        expect(fullWaitMs(0.5)).toBe(45_000);
        expect(fullWaitMs(0.999999)).toBeLessThan(60_000);
        const waits = Array.from({ length: 50 }, () => fullWaitMs());
        expect(waits.every((ms) => ms >= 30_000 && ms < 60_000)).toBe(true);
        expect(new Set(waits).size).toBeGreaterThan(1);
    });
});
