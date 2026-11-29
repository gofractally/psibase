import { describe, expect, it } from "vitest";

import {
    type LiveMessage,
    LiveSession,
    type LiveViewLike,
    liveSocketUrl,
    parseLiveMessage,
    retryDelayMs,
} from "./live-socket";

const u32 = (n: number) => [n & 255, (n >> 8) & 255, (n >> 16) & 255, n >>> 24];
const bytes = (...parts: number[][]) => new Uint8Array(parts.flat());

describe("parseLiveMessage", () => {
    it("reads subscribed and reset", () => {
        expect(parseLiveMessage(bytes([0], u32(7)))).toEqual({
            type: "subscribed",
            block: 7,
        });
        expect(parseLiveMessage(bytes([2], u32(0x01020304)))).toEqual({
            type: "reset",
            block: 0x01020304,
        });
    });

    it("reads a block's events: sizes first, then the bodies", () => {
        const msg = parseLiveMessage(
            bytes(
                [1],
                u32(300),
                u32(3),
                u32(2),
                u32(0),
                u32(3),
                [0xaa, 0xbb, 1, 2, 3],
            ),
        );
        expect(msg).toEqual({
            type: "events",
            block: 300,
            bodies: [
                new Uint8Array([0xaa, 0xbb]),
                new Uint8Array([]),
                new Uint8Array([1, 2, 3]),
            ],
        });
    });

    it("reads a block with no events", () => {
        expect(parseLiveMessage(bytes([1], u32(5), u32(0)))).toEqual({
            type: "events",
            block: 5,
            bodies: [],
        });
    });

    it("accepts an ArrayBuffer and a view into a larger buffer", () => {
        const whole = bytes([9, 9], [0], u32(4), [9]);
        expect(parseLiveMessage(whole.subarray(2, 7))).toEqual({
            type: "subscribed",
            block: 4,
        });
        expect(parseLiveMessage(bytes([0], u32(4)).buffer)).toEqual({
            type: "subscribed",
            block: 4,
        });
    });

    it("copies the bodies out of the message", () => {
        const raw = bytes([1], u32(1), u32(1), u32(1), [5]);
        const msg = parseLiveMessage(raw);
        raw[raw.length - 1] = 6;
        expect(msg.type === "events" && msg.bodies[0][0]).toBe(5);
    });

    it("refuses what it cannot read", () => {
        expect(() => parseLiveMessage(bytes([0]))).toThrow();
        expect(() => parseLiveMessage(bytes([3], u32(1)))).toThrow();
        expect(() => parseLiveMessage(bytes([0], u32(1), [0]))).toThrow();
        // Fewer sizes than the count says.
        expect(() =>
            parseLiveMessage(bytes([1], u32(1), u32(2), u32(0))),
        ).toThrow();
        // A count far past the end is refused, not allocated.
        expect(() =>
            parseLiveMessage(bytes([1], u32(1), u32(0xffffffff))),
        ).toThrow();
        // A body shorter than its size.
        expect(() =>
            parseLiveMessage(bytes([1], u32(1), u32(1), u32(4), [1, 2])),
        ).toThrow();
        // Bytes after the last body.
        expect(() =>
            parseLiveMessage(bytes([1], u32(1), u32(1), u32(1), [1, 2])),
        ).toThrow();
    });
});

describe("liveSocketUrl", () => {
    it("keeps the scheme and the port, and replaces the first label", () => {
        expect(
            liveSocketUrl({
                protocol: "http:",
                host: "tokens2.psibase.localhost:8080",
            }),
        ).toBe("ws://x-events.psibase.localhost:8080/subscribe");
        expect(
            liveSocketUrl({ protocol: "https:", host: "tokens2.example.com" }),
        ).toBe("wss://x-events.example.com/subscribe");
    });
});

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

    it("refresh (the fallback) asks again after what is queued, on the same socket", async () => {
        const h = harness();
        h.session.refresh(); // before the first wallet: nothing
        h.session.receive({ type: "subscribed", block: 10 });
        h.session.refresh(); // still before the first wallet: nothing
        h.calls[0].done.resolve(view(10, []));
        await tick();
        expect(h.calls).toHaveLength(1);

        h.session.receive(events(11));
        h.session.refresh();
        h.session.refresh();
        await tick();
        // The events first, then one query.
        expect(h.calls.map((c) => c.kind)).toEqual(["start", "apply"]);
        h.calls[1].done.resolve(view(11, [11]));
        await tick();
        expect(h.calls.map((c) => c.kind)).toEqual(["start", "apply", "start"]);
        h.session.receive(events(12)); // while the query is in flight
        h.calls[2].done.resolve(view(12, [11, 12]));
        await tick();
        // The query already covers block 12: it is not applied again.
        expect(h.calls).toHaveLength(3);
        expect(h.wallets.at(-1)).toEqual({ block: 12, applied: [11, 12] });
        expect(h.failures()).toBe(0);

        h.session.stop();
        h.session.refresh();
        await tick();
        expect(h.calls).toHaveLength(3);
    });
});
