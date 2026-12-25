import { describe, expect, it } from "vitest";

import { BATCH_WAIT_MS, combine as combineAt, deadline, dueAt, expiry, fromNonce, sendAt } from "./batch";
import { formatShares } from "./payline";
import { MAX_BATCH, practiceWork } from "./spin";

const work = { ...practiceWork(), difficulty: 4, closes: 1_000_000 };
const winner = (nonce: string, digest = "0".repeat(64)) => ({ nonce, digest });
const FOUND = 900_000;
const combine = (batch: Parameters<typeof combineAt>[0], of: typeof work, add: Parameters<typeof combineAt>[2]) => combineAt(batch, of, add, FOUND);

describe("batched work", () => {
    it("weighs the same sorted batch as the mining service across two spins", () => {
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

    it("keeps, of wins found before the page was loaded again, those the chain can still take", () => {
        const batch = combine(null, work, [winner("14"), winner("20"), winner("21")]);
        // The chain has taken none of them: the batch as it was.
        expect(fromNonce(batch, 0n)).toBe(batch);
        expect(fromNonce(batch, 14n)).toBe(batch);
        // It has taken the first two (its next is past them): the third waits, found when the first was.
        const rest = fromNonce({ ...batch, retry: true }, 21n);
        expect(rest?.winners).toEqual([winner("21")]);
        expect([rest?.since, rest?.retry, rest?.units]).toEqual([FOUND, true, combine(null, work, [winner("21")]).units]);
        // It has taken them all.
        expect(fromNonce(batch, 22n)).toBeNull();
    });

    it("preserves unsigned numeric order beyond 53 bits", () => {
        const values = ["2", "10", "9007199254740992", "9007199254740993", "18446744073709551615"];
        const sorted = combine(null, work, [...values].reverse().map((x) => winner(x)));
        expect(sorted.winners.map((w) => w.nonce)).toEqual(values);
        for (const n of ["-1", "18446744073709551616", "1e3", ""]) expect(() => combine(null, work, [winner(n)])).toThrow();
    });

    it("rejects what is no win, conflicting nonces and a change of round", () => {
        const first = combine(null, work, [winner("1")]);
        expect(() => combine(null, work, [])).toThrow();
        expect(() => combine(first, work, [winner("1", "0".repeat(63) + "2")])).toThrow(/Conflicting/);
        expect(() => combine(first, work, [winner("2", "f".repeat(64))])).toThrow(/target/);
        expect(() => combine(first, { ...work, account: "other" }, [winner("3")])).toThrow();
        expect(() => combine(first, { ...work, ticket: "other" }, [winner("4")])).toThrow();
        expect(() => combine(first, { ...work, window: work.window + 1 }, [winner("5")])).toThrow();
    });

    it("bounds the total for a batch of the strongest wins", () => {
        const full = combine(null, work, Array.from({ length: MAX_BATCH }, (_, i) => winner(String(i))));
        expect(full.units).toBe(MAX_BATCH * 10_000_000);
        expect(() => combine(full, work, [winner(String(MAX_BATCH))])).toThrow();
    });

    it("limits a pull to three seconds and ends it before the round's last twenty", () => {
        expect(deadline(work, 900_000)).toBe(903_000);
        expect(deadline(work, 979_000)).toBe(980_000);
        expect(expiry(work) - sendAt(work)).toBe(20_000);
        expect(() => expiry({ ...work, closes: Number.NaN })).toThrow();
    });

    it("is sent a minute after its first win, sooner when full or when its round is about to close", () => {
        const first = combineAt(null, work, [winner("1")], 900_000);
        expect(first.since).toBe(900_000);
        expect(dueAt(first)).toBe(900_000 + BATCH_WAIT_MS);
        // A later win does not put the batch off.
        const more = combineAt(first, work, [winner("2")], 930_000);
        expect(dueAt(more)).toBe(900_000 + BATCH_WAIT_MS);
        // Found late in the round: twenty seconds before the round takes no more.
        expect(dueAt(combineAt(null, work, [winner("1")], 970_000))).toBe(980_000);
        const full = combine(null, work, Array.from({ length: MAX_BATCH }, (_, i) => winner(String(i))));
        expect(dueAt(full)).toBe(0);
        // Sent and not answered: never by itself again. (And never dropped for the time: lib/waiting.ts.)
        expect(dueAt({ ...first, retry: true })).toBe(Number.POSITIVE_INFINITY);
    });
});
