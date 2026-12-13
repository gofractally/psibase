import { describe, expect, it } from "vitest";

import { measure, quality, remember, remembered } from "./ping";

describe("measuring a host's speed", () => {
    it("is the median of five round trips after one that is not counted", async () => {
        // A clock the test moves: the warm-up takes 900 ms (a new connection), then 30, 10, 500, 20, 40.
        const trips = [900, 30, 10, 500, 20, 40];
        let clock = 1000;
        let calls = 0;
        const speed = await measure(
            async () => {
                clock += trips[calls++];
            },
            () => clock,
            () => 77,
        );
        expect(calls).toBe(6);
        expect(speed).toEqual({ ms: 30, at: 77 });
    });
    it("fails when the host does not answer, and reports no number", async () => {
        let calls = 0;
        await expect(
            measure(async () => {
                if (++calls === 3) throw new Error("no answer");
            }),
        ).rejects.toThrow("no answer");
    });
    it("has a plain word for a number", () => {
        expect([0, 39, 40, 119, 120, 249, 250, 4000].map(quality)).toEqual(["quick", "quick", "fine", "fine", "slow", "slow", "very slow", "very slow"]);
    });
    it("remembers the last result for each host on this device", () => {
        const kept = new Map<string, string>();
        const storage = { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) };
        expect(remembered(storage)).toEqual({});
        remember(storage, "a.example", { ms: 18, at: 5 });
        remember(storage, "b.example", { ms: 64, at: 6 });
        remember(storage, "a.example", { ms: 21, at: 9 });
        expect(remembered(storage)).toEqual({ "a.example": { ms: 21, at: 9 }, "b.example": { ms: 64, at: 6 } });
        kept.set("hosts.speed.v1", "not json");
        expect(remembered(storage)).toEqual({});
    });
});
