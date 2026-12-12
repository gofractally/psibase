// STOP, at the miner (gofractally/psibase#2506): after `stop()` nothing
// of a run that was going reaches the page: no thread is left, no hash is
// counted, a proof found by a batch that was already running is dropped,
// and no timer of the miner is left to fire.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { FakeWorker, held } from "@/test/fakes";

import type { GpuMiner } from "./gpu";
import { type Job, Miner } from "./miner";

const job = (id: number): Job => ({ id, header: new Uint8Array(80), target: new Uint8Array(32).fill(0xff) });
const threads = (n: number) => ({ engine: "threads" as const, threads: n, effort: 1 });

const listen = () => {
    const heard = { hashes: 0, found: [] as number[], failed: [] as string[] };
    const miner = new Miner({
        hashes: (count) => void (heard.hashes += count),
        found: (id) => void heard.found.push(id),
        failed: (why) => void heard.failed.push(why),
    });
    return { miner, heard };
};

beforeEach(() => {
    FakeWorker.reset();
    vi.stubGlobal("Worker", FakeWorker);
    // (The clock too: the miner rests for a part of what a dispatch took.)
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date", "performance"] });
});
afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

describe("stop, with background threads", () => {
    it("terminates every thread in the same call", () => {
        const { miner } = listen();
        miner.start(threads(8), job(1));
        expect(FakeWorker.alive()).toHaveLength(8);
        miner.stop();
        expect(FakeWorker.alive()).toHaveLength(0);
        expect(miner.running).toBe(false);
    });

    it("drops a proof found by a batch that was already running", () => {
        const { miner, heard } = listen();
        miner.start(threads(2), job(1));
        const [first, second] = FakeWorker.made;
        first!.say({ kind: "ready" });
        second!.say({ kind: "ready" });
        first!.say({ kind: "found", id: 1, header: new Uint8Array(80) });
        expect(heard.found).toEqual([1]);
        miner.stop();
        // The batch the second thread was in when Stop was pressed ends with a proof: already posted, delivered now.
        second!.say({ kind: "hashes", id: 1, count: 5_000_000 });
        second!.say({ kind: "found", id: 1, header: new Uint8Array(80) });
        expect(heard.found).toEqual([1]);
        expect(heard.hashes).toBe(0);
    });

    it("gives a stopped thread no work when it reports ready late", () => {
        const { miner } = listen();
        miner.start(threads(1), job(1));
        const [slow] = FakeWorker.made;
        miner.stop();
        // (The fake throws if a terminated thread is sent anything.)
        expect(() => slow!.say({ kind: "ready" })).not.toThrow();
        expect(slow!.given).toEqual([]);
    });

    it("does not let a stopped run's thread speak into the next run", () => {
        const { miner, heard } = listen();
        miner.start(threads(1), job(1));
        const [old] = FakeWorker.made;
        miner.stop();
        miner.start(threads(1), job(2));
        old!.say({ kind: "found", id: 1, header: new Uint8Array(80) });
        old!.say({ kind: "hashes", id: 1, count: 1000 });
        expect(heard.found).toEqual([]);
        expect(heard.hashes).toBe(0);
        // The new run's own thread is heard.
        FakeWorker.made[1]!.say({ kind: "ready" });
        FakeWorker.made[1]!.say({ kind: "hashes", id: 2, count: 7 });
        expect(heard.hashes).toBe(7);
        expect(FakeWorker.made[1]!.given.map((g) => g.id)).toEqual([2]);
    });

    it("starts again after a stop", () => {
        const { miner } = listen();
        miner.start(threads(3), job(1));
        miner.stop();
        miner.start(threads(3), job(2));
        expect(FakeWorker.alive()).toHaveLength(3);
        expect(miner.running).toBe(true);
    });
});

describe("stop, on the graphics processor", () => {
    /** A graphics processor whose dispatches the test ends. */
    const graphics = () => {
        const dispatches: ReturnType<typeof held<{ count: number; nonce: number; tried: number }>>[] = [];
        const gpu = {
            adapter: "a fake adapter",
            scan: vi.fn(() => {
                const dispatch = held<{ count: number; nonce: number; tried: number }>();
                dispatches.push(dispatch);
                return dispatch.promise;
            }),
        } as unknown as GpuMiner;
        return { gpu, dispatches };
    };
    const onGraphics = { engine: "gpu" as const, threads: 1, effort: 0.1 };

    it("drops the proof of the dispatch that was in flight, and dispatches no more", async () => {
        const { miner, heard } = listen();
        const { gpu, dispatches } = graphics();
        miner.useGraphics(gpu);
        miner.start(onGraphics, job(1));
        await vi.advanceTimersByTimeAsync(0);
        expect(dispatches).toHaveLength(1);
        miner.stop();
        // The dispatch that was on the graphics processor ends, with a proof.
        dispatches[0]!.resolve({ count: 1, nonce: 42, tried: 65536 });
        await vi.advanceTimersByTimeAsync(60_000);
        expect(heard.found).toEqual([]);
        expect(heard.hashes).toBe(0);
        expect(dispatches).toHaveLength(1);
    });

    it("leaves no timer behind when it is stopped between two dispatches", async () => {
        const { miner } = listen();
        const { gpu, dispatches } = graphics();
        miner.useGraphics(gpu);
        miner.start(onGraphics, job(1));
        await vi.advanceTimersByTimeAsync(0);
        // A dispatch that took 100 ms at a tenth of the effort: the miner now rests 900 ms on a timer.
        vi.advanceTimersByTime(100);
        dispatches[0]!.resolve({ count: 0, nonce: 0, tried: 65536 });
        await vi.advanceTimersByTimeAsync(0);
        expect(vi.getTimerCount()).toBe(1);
        miner.stop();
        expect(vi.getTimerCount()).toBe(0);
        await vi.advanceTimersByTimeAsync(60_000);
        expect(dispatches).toHaveLength(1);
    });
});
