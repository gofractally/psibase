import { describe, expect, it } from "vitest";

import { payTable, rewardUnits, SLOT_COUNT, WEIGHT_SCALE } from "./payline";
import { localPayline, matchName, PAYING, slotResult } from "./points";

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

    it("pays points to a spin that found no proof, by its rank alone", () => {
        const offlineWin = hex(space / 10_000n);
        expect(localPayline(offlineWin, 1_000).pointUnits).toBeGreaterThan(0);
        expect(rewardUnits(offlineWin, 24)).toBe(0);
        // A round's difficulty changes nothing for a try that does not beat it.
        expect(localPayline(offlineWin, 1_000, 24)).toEqual(localPayline(offlineWin, 1_000));
    });
});

describe("a proof lands a match", () => {
    const target = (difficulty: number) => 1n << BigInt(256 - difficulty);
    // 6,000 tries at one in 16,384: about three spins in ten find a proof.
    const past = (times: bigint) => hex(target(14) / times - 1n);

    it("pays the lowest pair exactly at the target, where the spin's rank alone is a miss", () => {
        const digest = past(1n);
        expect(rewardUnits(digest, 14)).toBe(WEIGHT_SCALE);
        expect(localPayline(digest, 6_000)).toMatchObject({ award: 0, pointUnits: 0 });
        const found = localPayline(digest, 6_000, 14);
        expect(found).toMatchObject({ award: 2, slot: PAYING - 1, pointUnits: 6_000 * 2 * WEIGHT_SCALE / 1_000 });
        expect(new Set(found.reels).size).toBe(2);
        // The spin's rank is what it was: the reels are set by the find, the rank shown is the spin's.
        expect(found.percentile).toBe(localPayline(digest, 6_000).percentile);
    });

    it("lands a better match the further past the target, up to the top award", () => {
        const awards = [1n, 2n, 3n, 10n, 100n, 1_000n, 12_000n].map((times) => localPayline(past(times), 6_000, 14).award);
        expect(awards).toEqual([2, 10, 10, 20, 300, 1_000, 5_000]);
        for (let slot = 0; slot < PAYING; slot += 97) expect(slotResult(slot).award).toBeGreaterThan(0);
        expect(slotResult(PAYING).award).toBe(0);
    });

    it("keeps the spin's own rank where that is the better one, and a try at the target is no find", () => {
        // Ten tries: a find at the target is among the best 0.07% of such spins.
        expect(localPayline(past(1n), 10, 14)).toEqual(localPayline(past(1n), 10));
        expect(localPayline(past(1n), 10, 14).award).toBe(300);
        const atTheTarget = hex(target(14));
        expect(rewardUnits(atTheTarget, 14)).toBe(0);
        expect(localPayline(atTheTarget, 6_000, 14)).toEqual(localPayline(atTheTarget, 6_000));
    });
});

describe("the name of a match", () => {
    it("is the repeated symbol and how many of it, as the pay table writes it", () => {
        expect(matchName([1, 1, 2])).toBe("2 × Cherries");
        expect(matchName([2, 1, 1])).toBe("2 × Cherries");
        expect(matchName([8, 7, 8])).toBe("2 × Bolt");
        expect(matchName([0, 0, 0])).toBe("3 × Seven");
        expect(matchName([0, 1, 2])).toBe("");
    });
});
