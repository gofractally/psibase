import { afterEach, describe, expect, it, vi } from "vitest";

import { localPayline } from "./points";
import { type PowExports, TICKET_BYTES, toHex } from "./pow";
import { mine } from "./search";
import { MAX_BATCH, SPIN_MS, type WorkerReply, type WorkerRequest } from "./spin";

afterEach(() => vi.restoreAllMocks());

// Both hashes are real. At the default zero-bit target every nonce qualifies.
function fixture(msPerRun = 500, difficulty = 0) {
    let ms = 0;
    const ticket = new Uint8Array(TICKET_BYTES);
    ticket[32] = difficulty;
    const request: WorkerRequest = { id: 1, ticket: toHex(ticket), practice: false, deadline: SPIN_MS };
    const replies: WorkerReply[] = [];
    const run = vi.fn(() => {
        ms += msPerRun;
        return 0n;
    });
    const module: PowExports = {
        run,
        gas_limit: () => 20,
        gas_used: () => 10,
        completed: () => 1,
        output_hi: () => 0n,
    };
    const load = vi.fn(async () => module);
    const search = async (clock = () => ms, stopped = () => false) => {
        await mine(request, load, (reply) => replies.push(reply), clock, stopped);
        const last = replies.at(-1);
        if (last?.kind !== "complete") throw new Error("Missing worker completion");
        return last;
    };
    return { request, replies, run, load, search };
}

describe("local scoring", () => {
    it("lands on the same pair offline and live, even with one slot left in the batch", async () => {
        vi.spyOn(crypto, "getRandomValues").mockReturnValue(new BigUint64Array([613n]));
        const local = fixture(500, 4);
        local.request.practice = true;
        const limited = fixture(500, 4);
        limited.request.limit = 1;
        const offline = await local.search();
        const one = await limited.search();
        const full = await fixture(500, 4).search();
        expect(offline).toMatchObject({ attempts: 6, nonce: "618", winners: [], rewardUnits: 0 });
        expect(one.winners.map(w => w.nonce)).toEqual(["618"]);
        expect(full.winners.map(w => w.nonce)).toEqual(["616", "618"]);
        const line = localPayline(offline.digest, offline.attempts);
        expect(line).toMatchObject({ slot: 35_989, award: 2, pointUnits: 120 });
        expect(new Set(line.reels).size).toBe(2);
        for (const live of [one, full]) {
            expect(live).toEqual({ ...offline, winners: live.winners, rewardUnits: live.rewardUnits });
            expect(localPayline(live.digest, live.attempts)).toEqual(line);
        }
        for (const report of local.replies) expect(report).toMatchObject({ rewardUnits: 0 });
    });

    it.each([
        { start: 0n, bits: 14, nonce: "5", slot: 33_823, symbols: 2, award: 2 },
        { start: 238n, bits: 24, nonce: "243", slot: 834, symbols: 1, award: 200 },
        { start: 0n, bits: 24, nonce: "0", slot: 97_687, symbols: 3, award: 0 },
    ])("settles slot $slot when no digest meets the network target", async ({ start, bits, nonce, slot, symbols, award }) => {
        vi.spyOn(crypto, "getRandomValues").mockReturnValue(new BigUint64Array([start]));
        const result = await fixture(500, bits).search();
        expect(result).toMatchObject({ attempts: 6, winners: [], rewardUnits: 0, nonce });
        const line = localPayline(result.digest, result.attempts);
        expect(line).toMatchObject({ slot, award, pointUnits: 60 * award });
        expect(new Set(line.reels).size).toBe(symbols);
    });

    it("settles only the final result, keeping a live share on a local miss", async () => {
        vi.spyOn(crypto, "getRandomValues").mockReturnValue(new BigUint64Array([0n]));
        const f = fixture(500, 4);
        const result = await f.search();
        // This digest would land a pair after four attempts, then a miss after six.
        const progress = f.replies[3];
        expect(progress).toMatchObject({ kind: "progress", attempts: 4, digest: result.digest });
        expect(localPayline(result.digest, 4).slot).toBe(36_882);
        for (const report of f.replies) {
            expect(report).not.toHaveProperty("pointUnits");
            expect(report).not.toHaveProperty("hits");
        }
        expect(result).toMatchObject({ attempts: 6, nonce: "1", rewardUnits: 24_341 });
        expect(result.winners).toEqual([{ nonce: "1", digest: result.digest }]);
        const line = localPayline(result.digest, result.attempts);
        expect(line).toMatchObject({ slot: 53_934, pointUnits: 0, award: 0 });
        expect(new Set(line.reels).size).toBe(3);
    });
});

describe("ticket batches", () => {
    it("keeps searching after filling the maximum batch without exceeding the time or size limits", async () => {
        vi.spyOn(crypto, "getRandomValues").mockReturnValue(new BigUint64Array([0n]));
        const f = fixture(10);
        f.request.deadline = SPIN_MS * 10;
        f.request.limit = MAX_BATCH + 1;
        const result = await f.search();
        expect(result.winners).toHaveLength(MAX_BATCH);
        expect(new Set(result.winners.map(w => w.nonce)).size).toBe(MAX_BATCH);
        expect(f.run).toHaveBeenCalledTimes(SPIN_MS / 10);
        expect(result.elapsedMs).toBe(SPIN_MS);
    });

    it("replaces only the weakest proof and removes its weight when the ticket is full", async () => {
        vi.spyOn(crypto, "getRandomValues").mockReturnValue(new BigUint64Array([0n]));
        const f = fixture(250);
        f.request.limit = 3;
        const result = await f.search();
        expect(f.replies[2]).toMatchObject({ attempts: 3, rewardUnits: 157_084 });
        expect(f.replies[7]).toMatchObject({ attempts: 8, rewardUnits: 891_236 });
        expect(result).toMatchObject({ attempts: 12, nonce: "7", rewardUnits: 902_557 });
        expect(result.winners.map(w => w.nonce)).toEqual(["1", "7", "9"]);
    });

    it("honors the remaining slots and sorts numerically across uint64 rollover", async () => {
        const max = (1n << 64n) - 1n;
        vi.spyOn(crypto, "getRandomValues").mockReturnValue(new BigUint64Array([max - 1n]));
        const f = fixture(SPIN_MS / 5);
        f.request.limit = 5;
        const result = await f.search();
        expect(f.run).toHaveBeenCalledTimes(5);
        expect(result.winners.map(w => w.nonce)).toEqual(["0", "1", "2", String(max - 1n), String(max)]);
    });

    it("includes only qualifying nonces and reports the strongest one for the reels", async () => {
        vi.spyOn(crypto, "getRandomValues").mockReturnValue(new BigUint64Array([0n]));
        const f = fixture(250, 1);
        const result = await f.search();
        expect(result.winners.map(w => w.nonce)).toEqual(["1", "3", "4", "5", "6", "8", "9", "10"]);
        expect(result).toMatchObject({ nonce: "6", digest: result.winners[4].digest, bits: 5, attempts: 12 });
    });

    it("accumulates each winner's fixed-point weight through the final partial reporting interval", async () => {
        vi.spyOn(crypto, "getRandomValues").mockReturnValue(new BigUint64Array([0n]));
        const f = fixture(50, 1);
        f.request.deadline = 550;
        await f.search();
        expect(f.replies).toMatchObject([
            { kind: "progress", attempts: 3, rewardUnits: 28_600 },
            { kind: "progress", attempts: 6, rewardUnits: 70_559 },
            { kind: "progress", attempts: 9, rewardUnits: 378_496 },
            { kind: "complete", attempts: 11, rewardUnits: 452_709 },
        ]);
    });

    it("starts a fresh nonce range when a ticket is reused", async () => {
        vi.spyOn(crypto, "getRandomValues")
            .mockReturnValueOnce(new BigUint64Array([4n]))
            .mockReturnValueOnce(new BigUint64Array([42n]));
        const f = fixture(SPIN_MS);
        f.request.deadline = 2 * SPIN_MS;
        expect((await f.search()).nonce).toBe("4");
        const next = await f.search();
        expect(next.nonce).toBe("42");
        expect(next.winners).toEqual([{ nonce: "42", digest: next.digest }]);
    });

    it("does no work when the batch is already full", async () => {
        const f = fixture();
        f.request.limit = 0;
        await expect(f.search()).rejects.toThrow("capacity");
        expect(f.load).not.toHaveBeenCalled();
    });
});

describe("spin window", () => {
    it("skips generation if the worker receives an expired request", async () => {
        const f = fixture();
        await expect(f.search(() => SPIN_MS)).rejects.toThrow("not ready in time");
        expect(f.load).not.toHaveBeenCalled();
    });

    it("checks again after the input hash, before calling WebAssembly", async () => {
        const f = fixture();
        const times = [0, 1, SPIN_MS];
        await expect(f.search(() => times.shift() ?? SPIN_MS)).rejects.toThrow("not ready in time");
        expect(f.run).not.toHaveBeenCalled();
    });

    it("checks for Stop after the input hash and before entering WebAssembly", async () => {
        const f = fixture();
        const stopped = vi.fn().mockReturnValueOnce(false).mockReturnValue(true);
        await expect(f.search(undefined, stopped)).rejects.toThrow("not ready in time");
        expect(f.run).not.toHaveBeenCalled();
    });

    it("processes queued stop commands even before the first progress event", async () => {
        const f = fixture(10);
        let stopped = false;
        const poll = vi.fn(async () => { stopped = true; });
        await mine(f.request, f.load, reply => f.replies.push(reply),
            () => f.run.mock.calls.length * 10, () => stopped, poll);
        expect(poll).toHaveBeenCalledOnce();
        expect(f.run).toHaveBeenCalledTimes(4);
        expect(f.replies).toEqual([]);
    });

    it("never starts a second attempt after Stop", async () => {
        const f = fixture();
        await f.search(undefined, () => f.run.mock.calls.length > 0);
        expect(f.run).toHaveBeenCalledTimes(1);
    });

    it("excludes work completed past the caller's deadline", async () => {
        const f = fixture();
        f.request.deadline = 775;
        const result = await f.search();
        expect(f.run).toHaveBeenCalledTimes(2);
        expect(result.attempts).toBe(1);
        expect(result.winners).toEqual([{ nonce: result.nonce, digest: result.digest }]);
    });
});
