// HOW LONG ONE BATCH OF A BACKGROUND THREAD IS (gofractally/psibase#2506).
// It is what bounds a stop: the browser does not end a terminated thread
// in the middle of a call into WebAssembly. It waits for the call to
// return (Chromium: up to 2 s, then it forces it), so a thread goes on
// hashing after Stop for the rest of the batch it is in. The thread aims
// at batches of about 50 ms; these tests run the real worker file over a
// fake module with a clock of its own and measure every batch.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

/** Nonces the fake module tries a millisecond (a desktop's thread: 3 million a second). */
const SPEED = 3000;

type Said = { kind: string; id?: number; count?: number };

/**
 * Loads worker.ts as a thread of its own would: a `self` to post from and
 * be spoken to through, and the module. `next(nonce)`: the first nonce from
 * that one on that meets the target. Every call of `scan` moves the clock
 * by what it tried.
 */
/** No nonce meets the target. */
const never = () => Infinity;
/**
 * One nonce in `mean` meets it, at random as real hashes do (the gaps are
 * exponential), the same ones at every run of the test.
 */
const random = (mean: number) => {
    let seed = 20506;
    const gap = () => {
        seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
        return Math.max(1, Math.round(-Math.log((seed + 1) / 2 ** 32) * mean));
    };
    let meets = gap();
    return (from: number) => {
        while (meets < from) meets += gap();
        return meets;
    };
};
/** One nonce in every `period` meets it: those that are `at` after a multiple of it. */
const every = (period: number, at: number) => (from: number) => from + ((((at - from) % period) + period) % period);

const thread = async (next: (from: number) => number, speed = () => SPEED) => {
    let clock = 0;
    const batches: { tried: number; ms: number }[] = [];
    const said: Said[] = [];
    const self = { postMessage: (message: Said) => void said.push(message), onmessage: null as ((event: { data: unknown }) => void) | null };
    vi.stubGlobal("self", self);
    vi.stubGlobal("fetch", () => Promise.resolve({}));
    vi.spyOn(performance, "now").mockImplementation(() => clock);
    const memory = new WebAssembly.Memory({ initial: 1 });
    vi.spyOn(WebAssembly, "instantiateStreaming").mockResolvedValue({
        instance: {
            exports: {
                memory,
                buffer: () => 0,
                prepare: () => {},
                scan: (start: number, count: number) => {
                    const meets = next(start);
                    const found = meets < start + count ? BigInt(meets) : -1n;
                    const tried = found >= 0n ? meets - start + 1 : count;
                    const ms = tried / speed();
                    clock += ms;
                    batches.push({ tried, ms });
                    return found;
                },
            },
        },
    } as unknown as WebAssembly.WebAssemblyInstantiatedSource);
    vi.resetModules();
    await import("./worker");
    await vi.advanceTimersByTimeAsync(0);
    expect(said).toEqual([{ kind: "ready" }]);
    return {
        batches,
        said,
        /** The page gives work; the thread then runs `n` batches. */
        work: async (n: number, effort = 1) => {
            self.onmessage!({ data: { kind: "work", id: 1, header: new Uint8Array(80), target: new Uint8Array(32), time: 0, timeStep: 1, effort } });
            // (The first batch runs as the work arrives; each one after it when the thread comes back from its yield.)
            const first = batches.length - 1;
            while (batches.length < first + n) await vi.advanceTimersToNextTimerAsync();
        },
        /** The longest batch from the `from`th on: how many nonces it was asked to try would have taken this long. */
        longest: (from: number) => Math.max(...batches.slice(from).map((b) => b.ms)),
    };
};

beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
});
afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

describe("a background thread's batches", () => {
    it("settle near 50 ms when no proof is found", async () => {
        const t = await thread(never);
        await t.work(40);
        // (The first few grow from the small batch a thread starts with.)
        for (const batch of t.batches.slice(10)) expect(batch.ms).toBeGreaterThan(25);
        expect(t.longest(10)).toBeLessThanOrEqual(100);
    });

    it("stay under 100 ms at an easy target, where most batches end early with a proof", async () => {
        // A faucet's target: one hash in 2^18 meets it (a proof every 87 ms on this thread, on average).
        const t = await thread(random(262_144));
        await t.work(2000);
        expect(t.said.filter((m) => m.kind === "found").length).toBeGreaterThan(500);
        expect(t.longest(0)).toBeLessThanOrEqual(100);
    });

    it("stay under 100 ms when a proof is found at the very start of a batch", async () => {
        // One proof early in every stretch of a million nonces: the scan that finds it returns after a few microseconds.
        const t = await thread(every(1_000_000, 3));
        await t.work(200);
        expect(t.longest(0)).toBeLessThanOrEqual(100);
    });

    it("counts every hash tried, once", async () => {
        const t = await thread(random(262_144));
        await t.work(100);
        const counted = t.said.reduce((sum, m) => sum + (m.kind === "hashes" ? m.count! : 0), 0);
        expect(counted).toBe(t.batches.reduce((sum, b) => sum + b.tried, 0));
    });

    it("come back to 50 ms after the thread was slowed for a while (the device was busy)", async () => {
        let speed = SPEED;
        const t = await thread(never, () => speed);
        await t.work(20);
        speed = SPEED / 10;
        await t.work(20);
        // (The first slow batch is as long as it is: nothing knew. The ones after it are short again.)
        expect(t.longest(22)).toBeLessThanOrEqual(100);
        speed = SPEED;
        await t.work(20);
        expect(t.longest(42)).toBeLessThanOrEqual(100);
        // ...and long enough again: the thread is not left making batches too short to be worth a call.
        expect(t.batches.at(-1)!.ms).toBeGreaterThan(25);
    });

    it("grow back from batches too short to time", async () => {
        let speed = 20;
        const t = await thread(never, () => speed);
        await t.work(20);
        // (A slow device: a thousand nonces a batch. Then it is a thousand times faster: a batch takes a third of a millisecond.)
        speed = SPEED;
        await t.work(30);
        expect(t.batches.at(-1)!.ms).toBeGreaterThan(25);
        expect(t.longest(22)).toBeLessThanOrEqual(100);
    });
});
