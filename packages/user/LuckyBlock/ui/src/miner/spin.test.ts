import { describe, expect, it } from "vitest";

import { formatStrength, jackpotChance, proofStrength, rewardUnits } from "./payline";
import { fromHex, leadingZeroBits } from "./bytes";
import { TICKET_BYTES } from "./engine";
import { practiceWork, PRACTICE_BITS } from "./spin";

const hex = (value: bigint) => value.toString(16).padStart(64, "0");
const target = 1n << (256n - BigInt(PRACTICE_BITS));

describe("proof strength", () => {
    it("distinguishes two hashes that used to be one bit short", () => {
        const close = hex(target * 101n / 100n);
        const far = hex(target * 199n / 100n);
        for (const digest of [close, far]) {
            expect(leadingZeroBits(fromHex(digest))).toBe(PRACTICE_BITS - 1);
        }
        expect(formatStrength(proofStrength(close, PRACTICE_BITS))).toBe("99.00%");
        expect(formatStrength(proofStrength(far, PRACTICE_BITS))).toBe("50.25%");
    });

    it("never rounds a miss into a win and handles the strongest possible proof", () => {
        expect(proofStrength(hex(target), PRACTICE_BITS)).toBe(99.99);
        expect(proofStrength(hex(target - 1n), PRACTICE_BITS)).toBe(100);
        expect(proofStrength(hex(target / 2n - 1n), PRACTICE_BITS)).toBe(200);
        expect(Number.isFinite(proofStrength(hex(0n), PRACTICE_BITS))).toBe(true);
    });
});

describe("network eligibility", () => {
    it("reports network odds separately from local payout frequencies", () => {
        expect(jackpotChance(1, 24)).toBeCloseTo(1 / 2 ** 24, 15);
        expect(jackpotChance(64, 6)).toBeCloseTo(1 - (63 / 64) ** 64, 12);
        expect(jackpotChance(1_000, 4)).toBeGreaterThan(.99999);
        expect(jackpotChance(1_000, 24)).toBeLessThan(.00006);
    });

    it("agrees with the leading-bit test at every network difficulty", () => {
        for (let difficulty = 4; difficulty <= 24; ++difficulty) {
            const limit = 1n << BigInt(256 - difficulty);
            for (const hash of [0n, limit - 1n, limit, limit + 1n, (1n << 256n) - 1n]) {
                const digest = hex(hash);
                const hit = leadingZeroBits(fromHex(digest)) >= difficulty;
                expect(rewardUnits(digest, difficulty) > 0).toBe(hit);
                expect(proofStrength(digest, difficulty) >= 100).toBe(hit);
            }
        }
    });

    it("truncates network shares at four decimals and caps them at 1,000", () => {
        for (let d = 4; d <= 24; ++d) {
            const limit = 1n << BigInt(256 - d);
            for (const weight of [1, 2, 5, 10, 25, 100, 1_000]) {
                const cutoff = limit / BigInt(weight);
                expect(rewardUnits(hex(cutoff), d)).toBe(weight === 1 ? 0 : weight * 10_000 - 1);
                expect(rewardUnits(hex(cutoff - 1n), d)).toBe(weight * 10_000);
            }
        }
        expect(rewardUnits(hex(0n), PRACTICE_BITS)).toBe(10_000_000);
    });

    it("uses the normal proof format on a fresh seed for each practice spin", () => {
        const work = practiceWork();
        const bytes = fromHex(work.ticket);
        expect(bytes).toHaveLength(TICKET_BYTES);
        expect(bytes[32]).toBe(PRACTICE_BITS);
        expect(work.window).toBe(0);
        expect(work.program).toBe("");
        expect(practiceWork().ticket.slice(0, 64)).not.toBe(work.ticket.slice(0, 64));
    });
});
