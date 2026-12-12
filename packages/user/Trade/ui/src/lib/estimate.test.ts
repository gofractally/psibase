// The ticket's estimate is the service's own rule, leg by leg: against the mock of the service it gives the
// same base, quote and fee as the take itself, for buys and sells, with and without a limit, through the pool
// and through levels. And the fee is in what is PAID, on top (Amendment 16, R7).
import { describe, expect, it } from "vitest";

import { seeded } from "../mock/plugin";
import type { MockService } from "../mock/service";
import { type EstLevel, estimateTake, mostBuyable, mostSellable } from "./estimate";
import { fee } from "./num";

const levels = (s: MockService, side: number): EstLevel[] =>
    s.public.levels(1, side, 1000).edges.map(({ node }) => ({ m: node.m, x: node.x, remaining: BigInt(node.remaining) }));
const pool = (s: MockService): [bigint, bigint] => [BigInt(s.public.market(1)!.poolBase), BigInt(s.public.market(1)!.poolQuote)];

describe("the estimate of a take equals the take", () => {
    const cases: [number, bigint, { m: number; x: number } | null][] = [
        [0, 50_000n, null],
        [0, 700_000n, null],
        [0, 5_000_000n, null],
        [0, 5_000_000n, { m: 803, x: -3 }],
        [0, 100_000n, { m: 790, x: -3 }],
        [1, 50_000n, null],
        [1, 900_000n, null],
        [1, 6_000_000n, null],
        [1, 6_000_000n, { m: 797, x: -3 }],
        [1, 100_000n, { m: 810, x: -3 }],
        [0, 1n, null],
        [1, 3n, null],
    ];
    for (const [side, amount, limit] of cases) {
        it(`${side === 0 ? "buy" : "sell"} ${amount}${limit ? ` limit ${limit.m}` : ""}`, () => {
            const s = seeded(12).service;
            const [x, y] = pool(s);
            const e = estimateTake(side, amount, limit, x, y, levels(s, side === 0 ? 1 : 0));
            let got: { base: bigint; quote: bigint; fee: bigint } | null = null;
            try {
                got = s.take("carol", 1, side, amount, limit, false);
            } catch (refused) {
                // `nothing done`: the estimate says nothing would trade.
                expect(String(refused)).toContain("nothing done");
            }
            expect([e.base, e.quote, e.fee]).toEqual(got ? [got.base, got.quote, got.fee] : [0n, 0n, 0n]);
            expect(e.left).toBe(amount - e.base);
            // R7: a buy pays quote and fee in the quote token and gets the base; a sell gives base and fee in the base token and gets the WHOLE quote.
            expect([e.pays, e.gets]).toEqual(side === 0 ? [e.quote + e.fee, e.base] : [e.base + e.fee, e.quote]);
        });
    }

    it("what a sell takes from the balance is the base and its fee, and what it brings is the whole quote", () => {
        const s = seeded(12).service;
        const [x, y] = pool(s);
        const e = estimateTake(1, 900_000n, null, x, y, levels(s, 0));
        const before = [s.balance("carol", 1), s.balance("carol", 2)];
        s.take("carol", 1, 1, 900_000n, null, false);
        expect(before[0] - s.balance("carol", 1)).toBe(e.pays);
        expect(s.balance("carol", 2) - before[1]).toBe(e.gets);
        expect(e.pays).toBeGreaterThan(900_000n);
    });

    it("a level the page does not hold: the estimate says it is a floor", () => {
        const s = seeded(12).service;
        const [x, y] = pool(s);
        const few = levels(s, 1).slice(0, 2);
        const e = estimateTake(0, 50_000_000n, null, x, y, few, true);
        expect(e.partial).toBe(true);
        expect(estimateTake(0, 50_000n, null, x, y, few, true).partial).toBe(false);
    });
});

describe("the percent buttons leave room for the fee (Amendment 16, R7)", () => {
    it("a sell of all of a balance: the most base whose amount and fee together are within it, exactly", () => {
        for (const have of [0n, 1n, 2n, 999n, 1000n, 1001n, 1002n, 250_000n, 4_999_999_750_000n, 18446744073709551615n]) {
            const d = mostSellable(have);
            expect(d + fee(d) <= have || d === 0n).toBe(true);
            // One atom more would not fit.
            expect(d + 1n + fee(d + 1n) > have).toBe(true);
        }
        expect(mostSellable(1001n)).toBe(1000n);
        expect(mostSellable(1000n)).toBe(999n);
    });

    it("a sell of 100% of the balance goes through; one atom more would not", () => {
        const s = seeded(12).service;
        const have = s.balance("carol", 1);
        const d = mostSellable(have);
        expect(() => s.take("carol", 1, 1, d + 1n, { m: 512, x: -64 }, false)).toThrow("insufficient balance");
        // (All of it does not fit the book and the pool at once: a limit keeps it to what trades.)
        const small = 1_000_000n;
        s.withdraw("carol", 1, have - small);
        const all = mostSellable(small);
        s.take("carol", 1, 1, all, null, false);
        expect(s.balance("carol", 1)).toBeLessThan(2n);
    });

    it("a buy with a part of the balance: the most base that part pays for, fee included", () => {
        const s = seeded(12).service;
        const [x, y] = pool(s);
        const asks = levels(s, 1);
        for (const have of [0n, 10n, 1_000_000n, 250_000_000n]) {
            const d = mostBuyable(have, null, x, y, asks);
            if (d > 0n) expect(estimateTake(0, d, null, x, y, asks).pays <= have).toBe(true);
            const more = estimateTake(0, d + 1n, null, x, y, asks);
            expect(more.pays > have || more.left > 0n).toBe(true);
        }
        // It is what the service then charges: no more than the part.
        const part = 250_000_000n;
        const d = mostBuyable(part, null, x, y, asks);
        const before = s.balance("carol", 2);
        s.take("carol", 1, 0, d, null, false);
        expect(before - s.balance("carol", 2) <= part).toBe(true);
        expect(before - s.balance("carol", 2)).toBeGreaterThan((part * 99n) / 100n);
    });
});
