import { describe, expect, it } from "vitest";

import {
    LIVE_AFTER_MS,
    type LiveMessage,
    LiveSession,
    type LiveViewLike,
    fullRetryDelayMs,
    retryDelayMs,
} from "./live-socket";

describe("retryDelayMs", () => {
    it("waits 1s, 2s, 5s, then 10s", () => {
        expect([0, 1, 2, 3, 4, 50].map(retryDelayMs)).toEqual([
            1000, 2000, 5000, 10000, 10000, 10000,
        ]);
    });
});

describe("a node with no place for the socket", () => {
    it("is asked again 30 to 60 seconds later, not all pages at once", () => {
        expect(fullRetryDelayMs(0)).toBe(30_000);
        expect(fullRetryDelayMs(0.5)).toBe(45_000);
        expect(fullRetryDelayMs(0.999999)).toBeLessThan(60_000);
        const waits = Array.from({ length: 50 }, () => fullRetryDelayMs());
        expect(waits.every((ms) => ms >= 30_000 && ms < 60_000)).toBe(true);
        expect(new Set(waits).size).toBeGreaterThan(1);
    });

    it("has closed the socket well before a page takes it for live", () => {
        // The node closes such a socket about 2 s after its last request.
        expect(LIVE_AFTER_MS).toBeGreaterThan(2 * 2000);
        expect(LIVE_AFTER_MS).toBeLessThan(fullRetryDelayMs(0));
    });
});

type W = { block: number; applied: number[] };
type View = LiveViewLike<W>;

/** A promise the test settles by hand. */
const deferred = <T>() => {
    let resolve!: (value: T) => void;
    let reject!: (reason: unknown) => void;
    const promise = new Promise<T>((res, rej) => {
        resolve = res;
        reject = rej;
    });
    return { promise, resolve, reject };
};

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

const view = (block: number, applied: number[], restart = false): View => ({
    state: new Uint8Array([block]),
    wallet: { block, applied },
    restart,
});

const result = (block: number, status = 200): LiveMessage => ({
    type: "result",
    block,
    status,
    body: `answer at ${block}`,
});

const events = (block: number): LiveMessage => ({
    type: "events",
    block,
    bodies: [new Uint8Array([block])],
});

/** A session whose plugin calls the test answers one at a time. */
const harness = (withReset = false) => {
    const calls: {
        kind: "open" | "apply";
        block?: number;
        answer?: string;
        state?: Uint8Array;
        done: ReturnType<typeof deferred<View>>;
    }[] = [];
    const wallets: W[] = [];
    let failures = 0;
    let resets = 0;
    const session = new LiveSession<W>({
        open: (answer, block) => {
            const done = deferred<View>();
            calls.push({ kind: "open", answer, block, done });
            return done.promise;
        },
        apply: (state, block) => {
            const done = deferred<View>();
            calls.push({ kind: "apply", block, state, done });
            return done.promise;
        },
        onWallet: (w) => wallets.push(w),
        onFail: () => failures++,
        ...(withReset ? { onReset: () => resets++ } : {}),
    });
    return {
        session,
        calls,
        wallets,
        failures: () => failures,
        resets: () => resets,
    };
};

describe("LiveSession", () => {
    it("opens the view from the answer and its block, then applies later blocks in order", async () => {
        const h = harness();
        h.session.receive(events(9)); // before the answer: waits
        expect(h.calls).toHaveLength(0);
        h.session.receive(result(10));
        expect(h.calls.map((c) => [c.kind, c.answer, c.block])).toEqual([
            ["open", "answer at 10", 10],
        ]);

        // These arrive while `open` is in flight.
        h.session.receive(events(10));
        h.session.receive(events(11));
        h.session.receive(events(12));
        await tick();
        expect(h.calls).toHaveLength(1);

        h.calls[0].done.resolve(view(10, []));
        await tick();
        // The node sends nothing of block 10 or before; if it did, 9 and
        // 10 are passed over. 11 is applied to the opened state, alone.
        expect(h.wallets).toEqual([{ block: 10, applied: [] }]);
        expect(h.calls).toHaveLength(2);
        expect(h.calls[1].block).toBe(11);
        expect(h.calls[1].state).toEqual(new Uint8Array([10]));

        h.session.receive(events(13)); // while 11 is in flight
        await tick();
        expect(h.calls).toHaveLength(2);

        h.calls[1].done.resolve(view(11, [11]));
        await tick();
        expect(h.calls[2].block).toBe(12);
        expect(h.calls[2].state).toEqual(new Uint8Array([11]));
        h.calls[2].done.resolve(view(12, [11, 12]));
        await tick();
        expect(h.calls[3].block).toBe(13);
        h.calls[3].done.resolve(view(13, [11, 12, 13]));
        await tick();

        expect(h.calls).toHaveLength(4);
        expect(h.wallets.map((w) => w.block)).toEqual([10, 11, 12, 13]);
        expect(h.failures()).toBe(0);
    });

    it("applies a block that arrives when nothing is in flight", async () => {
        const h = harness();
        h.session.receive(result(1));
        h.calls[0].done.resolve(view(1, []));
        await tick();
        h.session.receive(events(1));
        await tick();
        expect(h.calls).toHaveLength(1);
        h.session.receive(events(2));
        await tick();
        expect(h.calls).toHaveLength(2);
        expect(h.calls[1].block).toBe(2);
    });

    it("applies every part of a block that comes in several messages, and nothing of the answer's block", async () => {
        const h = harness();
        h.session.receive(result(5));
        h.calls[0].done.resolve(view(5, []));
        await tick();
        // The answer's own block, should the node repeat any of it.
        h.session.receive(events(5));
        await tick();
        expect(h.calls).toHaveLength(1);
        // Block 6 in three parts, a transaction at a time; the second and
        // third arrive while the first is being applied.
        h.session.receive(events(6));
        h.session.receive(events(6));
        h.session.receive(events(6));
        await tick();
        expect(h.calls).toHaveLength(2);
        h.calls[1].done.resolve(view(6, [6]));
        await tick();
        expect(h.calls).toHaveLength(3);
        expect(h.calls[2].block).toBe(6);
        expect(h.calls[2].state).toEqual(new Uint8Array([6]));
        h.calls[2].done.resolve(view(6, [6, 6]));
        await tick();
        h.calls[3].done.resolve(view(6, [6, 6, 6]));
        await tick();
        // A part of an earlier block after that is not applied.
        h.session.receive(events(5));
        h.session.receive(events(7));
        await tick();
        expect(h.calls.map((c) => c.block)).toEqual([5, 6, 6, 6, 7]);
        expect(h.wallets.map((w) => w.applied.length)).toEqual([0, 1, 2, 3]);
        expect(h.failures()).toBe(0);
    });

    it("ignores a second answer", async () => {
        const h = harness();
        h.session.receive(result(1));
        h.session.receive(result(2));
        expect(h.calls).toHaveLength(1);
    });

    it("fails on an answer that is not a 200, without opening a view", async () => {
        const h = harness();
        h.session.receive(result(1, 404));
        h.session.receive(events(2));
        await tick();
        expect(h.failures()).toBe(1);
        expect(h.calls).toHaveLength(0);
    });

    it("fails once on a gap, before or after the answer", async () => {
        const before = harness();
        before.session.receive({ type: "gap", block: 5 });
        before.session.receive(result(6));
        expect(before.failures()).toBe(1);
        expect(before.calls).toHaveLength(0);

        const after = harness();
        after.session.receive(result(1));
        after.calls[0].done.resolve(view(1, []));
        await tick();
        after.session.receive({ type: "gap", block: 5 });
        after.session.receive(events(6));
        await tick();
        expect(after.failures()).toBe(1);
        expect(after.calls).toHaveLength(1);
    });

    it("fails once on reset, and then does nothing", async () => {
        const h = harness();
        h.session.receive(result(1));
        h.calls[0].done.resolve(view(1, []));
        await tick();
        h.session.receive({ type: "reset", block: 2 });
        h.session.receive({ type: "reset", block: 2 });
        h.session.receive(events(3));
        await tick();
        expect(h.failures()).toBe(1);
        expect(h.calls).toHaveLength(1);
    });

    it("reports a reset apart from a failure when the caller wants to know, and then does nothing", async () => {
        const h = harness(true);
        h.session.receive(result(3));
        h.calls[0].done.resolve(view(3, []));
        await tick();
        h.session.receive({ type: "reset", block: 3 });
        h.session.receive(events(4));
        h.session.receive({ type: "reset", block: 3 });
        await tick();
        expect(h.resets()).toBe(1);
        expect(h.failures()).toBe(0);
        expect(h.calls).toHaveLength(1);
        // A gap is still a failure.
        const g = harness(true);
        g.session.receive({ type: "gap", block: 3 });
        expect(g.failures()).toBe(1);
        expect(g.resets()).toBe(0);
    });

    it("fails when the plugin asks to restart, without showing that wallet", async () => {
        const h = harness();
        h.session.receive(result(1));
        h.calls[0].done.resolve(view(1, []));
        await tick();
        h.session.receive(events(2));
        h.session.receive(events(3));
        await tick();
        h.calls[1].done.resolve(view(2, [2], true));
        await tick();
        expect(h.failures()).toBe(1);
        expect(h.wallets).toHaveLength(1);
        expect(h.calls).toHaveLength(2);
    });

    it("fails when a call fails", async () => {
        const h = harness();
        h.session.receive(result(1));
        h.calls[0].done.reject(new Error("no"));
        await tick();
        expect(h.failures()).toBe(1);
        expect(h.wallets).toHaveLength(0);
    });

    it("says when all that was received has been applied: at once with nothing in flight, otherwise after the answer and the events behind it", async () => {
        const h = harness();
        let settled = 0;
        // Nothing was asked yet.
        await h.session.settled();
        h.session.receive(result(10));
        h.session.receive(events(11));
        void h.session.settled().then(() => settled++);
        await tick();
        expect(settled).toBe(0);
        h.calls[0].done.resolve(view(10, []));
        await tick();
        // The answer is shown; the block behind it is with the plugin.
        expect(h.wallets).toHaveLength(1);
        expect(settled).toBe(0);
        h.calls[1].done.resolve(view(11, [11]));
        await tick();
        expect(settled).toBe(1);
        expect(h.wallets.map((w) => w.block)).toEqual([10, 11]);
        await h.session.settled();
        // And so it is after events that had nothing new in them (of
        // the answer's own block).
        h.session.receive(events(10));
        await h.session.settled();
        expect(h.calls).toHaveLength(2);
    });

    it("is settled once it has ended, whatever was in flight", async () => {
        const stopped = harness();
        stopped.session.receive(result(1));
        let settled = 0;
        void stopped.session.settled().then(() => settled++);
        await tick();
        expect(settled).toBe(0);
        stopped.session.stop();
        await tick();
        expect(settled).toBe(1);

        const failed = harness();
        failed.session.receive(result(1));
        void failed.session.settled().then(() => settled++);
        failed.calls[0].done.reject(new Error("the plugin broke"));
        await tick();
        expect(settled).toBe(2);
        expect(failed.failures()).toBe(1);
    });

    it("drops the answer of a call that was in flight when stopped", async () => {
        const h = harness();
        h.session.receive(result(1));
        h.session.stop();
        h.calls[0].done.resolve(view(1, []));
        await tick();
        expect(h.wallets).toHaveLength(0);
        expect(h.failures()).toBe(0);
    });
});
