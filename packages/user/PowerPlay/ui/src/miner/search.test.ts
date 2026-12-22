import { createHash } from "node:crypto";
import { describe, expect, it, vi } from "vitest";

import { leadingZeroBits, toHex } from "./bytes";
import { type Engine, MAX_WINS, TICKET_BYTES } from "./engine";
import { rewardUnits } from "./payline";
import { localPayline } from "./points";
import { mine } from "./search";
import { MAX_BATCH, MAX_NONCE, SPIN_MS, type WorkerReply, type WorkerRequest } from "./spin";

// A stand-in for a round's miner: a nonce's digest is a hash of the nonce, so which nonces win at a
// difficulty is fixed and a test can say them. Each try takes `msPerTry` of the test's clock.
const digestOf = (nonce: bigint) => new Uint8Array(createHash("sha256").update(nonce.toString()).digest());
const wins = (nonce: bigint, difficulty: number) => leadingZeroBits(digestOf(nonce)) >= difficulty;

function fixture(msPerTry = 100, difficulty = 0) {
    let ms = 0;
    const ticket = new Uint8Array(TICKET_BYTES);
    ticket[32] = difficulty;
    const request: WorkerRequest = { id: 1, ticket: toHex(ticket), program: "", first: "0", practice: false, deadline: SPIN_MS };
    const replies: WorkerReply[] = [];
    const runs: { first: bigint; tries: number }[] = [];
    const engine: Engine = {
        search(ticket, first, tries) {
            runs.push({ first, tries });
            let best: { nonce: bigint; digest: Uint8Array } | undefined;
            const found = [];
            let tried = 0;
            for (let nonce = first; tried < tries && nonce <= MAX_NONCE; nonce++) {
                const digest = digestOf(nonce);
                tried++;
                ms += msPerTry;
                if (!best || toHex(digest) < toHex(best.digest)) best = { nonce, digest };
                if (leadingZeroBits(digest) >= ticket[32]) {
                    found.push({ nonce, digest });
                    if (found.length === MAX_WINS) break;
                }
            }
            return { tried, best: best ?? { nonce: first, digest: new Uint8Array(32).fill(255) }, wins: found };
        },
    };
    const load = vi.fn(async () => engine);
    const search = async (clock = () => ms, stopped = () => false) => {
        await mine(request, load, (reply) => replies.push(reply), clock, stopped);
        const last = replies.at(-1);
        if (last?.kind !== "complete") throw new Error("Missing worker completion");
        return last;
    };
    return { request, replies, runs, load, search, tries: () => runs.reduce((sum, run) => sum + run.tries, 0) };
}

describe("a spin", () => {
    it("tries nonces from the first on, keeps the wins ascending and says where it stopped", async () => {
        const f = fixture(100, 2);
        f.request.first = "1000";
        const result = await f.search();
        // Thirty tries of 100 ms fill the spin's three seconds.
        expect(result.attempts).toBe(30);
        expect(result.next).toBe("1030");
        const tried = Array.from({ length: 30 }, (_, i) => 1000n + BigInt(i));
        const won = tried.filter((nonce) => wins(nonce, 2));
        expect(won.length).toBeGreaterThan(1);
        expect(result.winners).toEqual(won.map((nonce) => ({ nonce: nonce.toString(), digest: toHex(digestOf(nonce)) })));
        expect(result.rewardUnits).toBe(result.winners.reduce((sum, w) => sum + rewardUnits(w.digest, 2), 0));
        // The smallest digest of all the tries settles the reels, win or not.
        const best = tried.map((nonce) => ({ nonce, digest: toHex(digestOf(nonce)) })).sort((a, b) => (a.digest < b.digest ? -1 : 1))[0];
        expect(result).toMatchObject({ nonce: best.nonce.toString(), digest: best.digest, bits: leadingZeroBits(digestOf(best.nonce)) });
        expect(localPayline(result.digest, result.attempts).slot).toBeGreaterThanOrEqual(0);
    });

    it("keeps no win of a local spin, and settles on the same digest", async () => {
        const local = fixture(100, 2);
        local.request.practice = true;
        const offline = await local.search();
        const live = await fixture(100, 2).search();
        expect(offline).toMatchObject({ winners: [], rewardUnits: 0 });
        expect(live.winners.length).toBeGreaterThan(0);
        expect(offline).toEqual({ ...live, winners: [], rewardUnits: 0 });
        for (const report of local.replies) expect(report).toMatchObject({ rewardUnits: 0 });
    });

    it("keeps the strongest wins that fit when there are more than the batch has room for", async () => {
        const f = fixture(100);
        f.request.limit = 3;
        const result = await f.search();
        // Every nonce wins at no difficulty: the three smallest digests of the thirty, by nonce.
        const all = Array.from({ length: 30 }, (_, i) => ({ nonce: BigInt(i), digest: toHex(digestOf(BigInt(i))) }));
        const strongest = [...all].sort((a, b) => (a.digest < b.digest ? -1 : 1)).slice(0, 3);
        const byNonce = strongest.sort((a, b) => (a.nonce < b.nonce ? -1 : 1));
        expect(result.attempts).toBe(30);
        expect(result.winners).toEqual(byNonce.map(({ nonce, digest }) => ({ nonce: nonce.toString(), digest })));
        expect(result.rewardUnits).toBe(byNonce.reduce((sum, w) => sum + rewardUnits(w.digest, 0), 0));
    });

    it("never keeps more than a transaction carries", async () => {
        const f = fixture(10);
        f.request.limit = MAX_BATCH + 5;
        const result = await f.search();
        expect(result.winners).toHaveLength(MAX_BATCH);
        expect(new Set(result.winners.map((w) => w.nonce)).size).toBe(MAX_BATCH);
        const nonces = result.winners.map((w) => BigInt(w.nonce));
        expect(nonces).toEqual([...nonces].sort((a, b) => (a < b ? -1 : 1)));
    });

    it("steers a run of tries to about forty milliseconds", async () => {
        const f = fixture(1, 40);
        await f.search();
        expect(f.runs[0].tries).toBe(1);
        expect(f.runs.at(-1)!.tries).toBe(40);
        // No nonce is tried twice or skipped.
        let next = 0n;
        for (const run of f.runs) {
            expect(run.first).toBe(next);
            next += BigInt(run.tries);
        }
    });

    it("ends at the largest nonce there is", async () => {
        const f = fixture(100);
        f.request.first = (MAX_NONCE - 2n).toString();
        const result = await f.search();
        expect(result.attempts).toBe(3);
        expect(result.winners.map((w) => w.nonce)).toEqual([MAX_NONCE - 2n, MAX_NONCE - 1n, MAX_NONCE].map(String));
        expect(result.next).toBe((MAX_NONCE + 1n).toString());
    });

    it("refuses a batch with no room, and a first nonce that is none", async () => {
        const f = fixture();
        f.request.limit = 0;
        await expect(f.search()).rejects.toThrow("capacity");
        f.request.limit = undefined;
        for (const first of ["-1", "1.5", "", (MAX_NONCE + 1n).toString()]) {
            f.request.first = first;
            await expect(f.search()).rejects.toThrow("first nonce");
        }
        expect(f.load).not.toHaveBeenCalled();
    });
});

describe("the spin's time", () => {
    it("makes no miner for a request that came too late", async () => {
        const f = fixture();
        await expect(f.search(() => SPIN_MS)).rejects.toThrow("not ready in time");
        expect(f.load).not.toHaveBeenCalled();
    });

    it("tries nothing when the miner was ready only after the time", async () => {
        const f = fixture();
        const times = [0, SPIN_MS];
        await expect(f.search(() => times.shift() ?? SPIN_MS)).rejects.toThrow("not ready in time");
        expect(f.runs).toEqual([]);
    });

    it("does not count a run that ended after the caller's deadline", async () => {
        const f = fixture(500);
        f.request.deadline = 775;
        const result = await f.search();
        // The first run of one try ended at 500 ms; the second ended at 1,000, past the deadline.
        expect(f.runs).toHaveLength(2);
        expect(result.attempts).toBe(1);
        expect(result.next).toBe("1");
        expect(result.winners).toEqual([{ nonce: "0", digest: toHex(digestOf(0n)) }]);
    });

    it("reads a Stop between runs and says nothing after it", async () => {
        const f = fixture(10);
        let stopped = false;
        const poll = vi.fn(async () => {
            stopped = true;
        });
        await mine(f.request, f.load, (reply) => f.replies.push(reply), () => f.tries() * 10, () => stopped, poll);
        expect(poll).toHaveBeenCalledOnce();
        expect(f.runs).toHaveLength(1);
        expect(f.replies).toEqual([]);
    });

    it("never starts a second run after Stop", async () => {
        const f = fixture();
        await mine(f.request, f.load, (reply) => f.replies.push(reply), () => f.tries() * 100, () => f.runs.length > 0);
        expect(f.runs).toHaveLength(1);
        expect(f.replies).toEqual([]);
    });
});
