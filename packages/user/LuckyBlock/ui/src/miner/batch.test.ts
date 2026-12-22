import { describe, expect, it } from "vitest";

import { additionalPow, combine, deadline, expiry, sendAt } from "./batch";
import { formatShares } from "./payline";
import { MAX_BATCH, practiceWork } from "./spin";

const work = { ...practiceWork(), difficulty: 4, expires_at: "1000" };
const winner = (nonce: string, digest = "0".repeat(64)) => ({ nonce, digest });

describe("batched work", () => {
    it("values only the extra payout, including dilution of earlier shares", () => {
        expect(additionalPow(0n, 0n, 0n)).toBe(0n);
        expect(additionalPow(0n, 0n, 1n)).toBe(1_000_000n);
        expect(additionalPow(1n, 0n, 1n)).toBe(0n);
        expect(additionalPow(0n, 100_000_000n, 56_598n)).toBe(565n);
        expect(additionalPow(1n, 3n, 2n)).toBe(250_000n);
        expect(additionalPow(2n ** 63n, 2n ** 63n, 100n)).toBe(0n);
    });

    it("credits the same sorted batch as the Rust plugin and verifier across two spins", () => {
        const low = winner("14", "0e47b41cae2c61643d43a9d9f57381d5560cc1dc0f871d6020ef5bfbd8f896e0");
        const middle = winner("20", "053f57618d1724a6f6226ce42312fe083856caca6d4795ee591f470d8a8cafec");
        const high = winner("21", "0abc54ef95129519189b58a3c04e53b2b20e6f6d12a9a7cbd55f665fb53668be");
        const first = combine(null, work, [high, middle]);
        const next = combine(first, work, [low, middle]);
        expect(next.winners).toEqual([low, middle, high]);
        expect(next.units).toBe(56_598);
        expect(formatShares(next.units)).toBe("5.6598");
        expect(formatShares("10001")).toBe("1.0001");
        expect(first.units).toBe(45_394);
    });

    it("preserves unsigned numeric order beyond 53 bits", () => {
        const values = ["2", "10", "9007199254740992", "9007199254740993", "18446744073709551615"];
        const sorted = combine(null, work, [...values].reverse().map(x => winner(x)));
        expect(sorted.winners.map(w => w.nonce)).toEqual(values);
        for (const n of ["-1", "18446744073709551616"])
            expect(() => combine(null, work, [winner(n)])).toThrow();
    });

    it("rejects invalid proofs, conflicting nonces and ticket changes", () => {
        const first = combine(null, work, [winner("1")]);
        expect(() => combine(null, work, [])).toThrow();
        expect(() => combine(first, work, [winner("1", "0".repeat(63) + "2")])).toThrow(/Conflicting/);
        expect(() => combine(first, work, [winner("2", "f".repeat(64))])).toThrow(/target/);
        expect(() => combine(first, { ...work, account: "other" }, [winner("3")])).toThrow();
        expect(() => combine(first, { ...work, ticket: "other" }, [winner("4")])).toThrow();
    });

    it("bounds the total for a batch of jackpot proofs", () => {
        const full = combine(null, work, Array.from({ length: MAX_BATCH }, (_, i) => winner(String(i))));
        expect(full.units).toBe(1_000_000_000);
        expect(() => combine(full, work, [winner(String(MAX_BATCH))])).toThrow();
    });

    it("limits normal pulls to three seconds and clips them before the dispatch margin", () => {
        expect(deadline(work, 990_000)).toBe(993_000);
        expect(deadline(work, 994_000)).toBe(995_000);
        expect(expiry(work) - sendAt(work)).toBe(5_000);
        expect(() => expiry({ ...work, expires_at: "bad" })).toThrow();
    });
});
