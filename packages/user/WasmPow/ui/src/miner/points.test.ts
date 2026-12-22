import { describe, expect, it } from "vitest";

import { payTable, rewardUnits, SLOT_COUNT, WEIGHT_SCALE } from "./payline";
import { localPayline, slotResult } from "./points";

const space = 1n << 256n;
const hex = (hash: bigint) => hash.toString(16).padStart(64, "0");

describe("local pay table", () => {
    it("reproduces the numerical payout distribution over every slot", () => {
        expect(SLOT_COUNT).toBe(373_248);
        const counts: Record<number, number> = {};
        let total = 0;
        for (let i = 0; i < SLOT_COUNT; ++i) {
            // Midpoint of the i-th probability interval for a single attempt.
            const digest = hex(BigInt(2 * i + 1) * space / BigInt(2 * SLOT_COUNT));
            const { award, slot } = localPayline(digest, 1);
            if (slot !== i) throw new Error(`Slot ${i} resolved to ${slot}`);
            counts[award] = (counts[award] ?? 0) + 1;
            total += award;
        }
        expect(counts).toEqual({
            5000: 4, 1000: 92, 600: 56, 400: 30, 300: 336, 200: 2182, 120: 36,
            80: 121, 60: 108, 40: 1015, 20: 3311, 10: 17373, 4: 812, 2: 19488, 0: 328284,
        });
        expect(SLOT_COUNT - counts[0]).toBe(44_964);
        expect(total).toBe(1_038_054);
    });

    it("assigns every symbol layout to one award, including every pair position", () => {
        const triples = [5_000, 120, 300, 200, 600, 80, 1_000, 60, 400];
        const pairs = [40, 2, 4, 4, 10, 2, 20, 2, 10];
        const pictures = new Set<string>();
        let start = 0;
        for (const row of payTable) {
            for (let i = 0; i < row.stops.length * (row.matches === 3 ? 1 : 24); i++) {
                const { reels, award } = slotResult(start, BigInt(i));
                const [a, b, c] = reels;
                expect(award).toBe(row.award);
                if (row.matches === 3) {
                    expect(reels).toEqual([a, a, a]);
                    expect(award).toBe(triples[a]);
                } else {
                    expect(new Set(reels).size).toBe(2);
                    expect(award).toBe(pairs[a === b || a === c ? a : b]);
                }
                pictures.add(reels.join(","));
            }
            start += row.count;
        }
        for (let i = 0; i < 504; ++i) {
            const { reels, award } = slotResult(start, BigInt(i));
            expect(award).toBe(0);
            expect(new Set(reels).size).toBe(3);
            pictures.add(reels.join(","));
        }
        expect(pictures.size).toBe(9 ** 3);
    });

    it("uses low digest bits to vary the reels within a given award", () => {
        const digest = space / 10n;
        const a = localPayline(hex(digest), 1);
        const b = localPayline(hex(digest + 1n), 1);
        expect(a.award).toBe(2);
        expect(b.slot).toBe(a.slot);
        expect(b.reels).not.toEqual(a.reels);
    });
});

describe("best hash of a spin", () => {
    it("uses the minimum's CDF and clamps both extremes to real slots", () => {
        expect(localPayline(hex(0n), 500)).toMatchObject({ slot: 0, award: 5_000, percentile: 100, reels: [0, 0, 0] });
        expect(localPayline(hex(space - 1n), 500)).toMatchObject({ slot: SLOT_COUNT - 1, award: 0, percentile: 0 });
        const middle = hex(space / 2n - 1n);
        expect(localPayline(middle, 1)).toMatchObject({ slot: SLOT_COUNT / 2, percentile: 50 });
        expect(localPayline(middle, 2)).toMatchObject({ slot: SLOT_COUNT * 3 / 4, percentile: 25 });
        expect(() => localPayline(middle, 0)).toThrow("attempt");
    });

    it.each([1, 500, 1_000, 4_000])("scales points at the same percentile for %i attempts", attempts => {
        // The 90th percentile lies in the 2-point pair tier.
        const rank = BigInt((1 - 0.9 ** (1 / attempts)) * 2 ** 256);
        const line = localPayline(hex(rank - 1n), attempts);
        expect(line.percentile).toBeCloseTo(90, 8);
        expect(line.slot).toBe(Math.floor(SLOT_COUNT / 10));
        expect(line.award).toBe(2);
        expect(line.pointUnits).toBe(2 * WEIGHT_SCALE * attempts / 1_000);
    });

    it("scores local points independently of network eligibility", () => {
        const offlineWin = hex(space / 10_000n);
        expect(localPayline(offlineWin, 1_000).pointUnits).toBeGreaterThan(0);
        expect(rewardUnits(offlineWin, 24)).toBe(0);
        const networkWin = hex(space / 16n - 1n);
        expect(localPayline(networkWin, 100).pointUnits).toBe(0);
        expect(rewardUnits(networkWin, 4)).toBe(WEIGHT_SCALE);
    });
});
