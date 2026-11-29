import { describe, expect, it } from "vitest";

import {
    type LiveMessage,
    LiveSession,
    type LiveViewLike,
    retryDelayMs,
} from "./live-socket";

describe("retryDelayMs", () => {
    it("waits 1s, 2s, 5s, then 10s", () => {
        expect([0, 1, 2, 3, 4, 50].map(retryDelayMs)).toEqual([
            1000, 2000, 5000, 10000, 10000, 10000,
        ]);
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

const events = (block: number): LiveMessage => ({
    type: "events",
    block,
    bodies: [new Uint8Array([block])],
});

/** A session whose plugin calls the test answers one at a time. */
const harness = () => {
    const calls: {
        kind: "start" | "apply";
        block?: number;
        state?: Uint8Array;
        done: ReturnType<typeof deferred<View>>;
    }[] = [];
    const wallets: W[] = [];
    let failures = 0;
    const session = new LiveSession<W>({
        start: () => {
            const done = deferred<View>();
            calls.push({ kind: "start", done });
            return done.promise;
        },
        apply: (state, block) => {
            const done = deferred<View>();
            calls.push({ kind: "apply", block, state, done });
            return done.promise;
        },
        onWallet: (w) => wallets.push(w),
        onFail: () => failures++,
    });
    return { session, calls, wallets, failures: () => failures };
};

describe("LiveSession", () => {
    it("asks once after subscribed, then applies later blocks in order", async () => {
        const h = harness();
        h.session.receive(events(9)); // before subscribed: waits
        expect(h.calls).toHaveLength(0);
        h.session.receive({ type: "subscribed", block: 10 });
        expect(h.calls.map((c) => c.kind)).toEqual(["start"]);

        // These arrive while `start` is in flight.
        h.session.receive(events(10));
        h.session.receive(events(11));
        h.session.receive(events(12));
        await tick();
        expect(h.calls).toHaveLength(1);

        h.calls[0].done.resolve(view(10, []));
        await tick();
        // 9 and 10 are skipped; 11 is applied to start's state, alone.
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
        h.session.receive({ type: "subscribed", block: 1 });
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

    it("ignores a second subscribed", async () => {
        const h = harness();
        h.session.receive({ type: "subscribed", block: 1 });
        h.session.receive({ type: "subscribed", block: 2 });
        expect(h.calls).toHaveLength(1);
    });

    it("fails once on reset, and then does nothing", async () => {
        const h = harness();
        h.session.receive({ type: "subscribed", block: 1 });
        h.calls[0].done.resolve(view(1, []));
        await tick();
        h.session.receive({ type: "reset", block: 2 });
        h.session.receive({ type: "reset", block: 2 });
        h.session.receive(events(3));
        await tick();
        expect(h.failures()).toBe(1);
        expect(h.calls).toHaveLength(1);
    });

    it("fails when the plugin asks to restart, without showing that wallet", async () => {
        const h = harness();
        h.session.receive({ type: "subscribed", block: 1 });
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
        h.session.receive({ type: "subscribed", block: 1 });
        h.calls[0].done.reject(new Error("no"));
        await tick();
        expect(h.failures()).toBe(1);
        expect(h.wallets).toHaveLength(0);
    });

    it("drops the answer of a call that was in flight when stopped", async () => {
        const h = harness();
        h.session.receive({ type: "subscribed", block: 1 });
        h.session.stop();
        h.calls[0].done.resolve(view(1, []));
        await tick();
        expect(h.wallets).toHaveLength(0);
        expect(h.failures()).toBe(0);
    });
});
