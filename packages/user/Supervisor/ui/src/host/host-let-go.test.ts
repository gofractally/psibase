// @vitest-environment node
// A SUBSCRIPTION THE NODE ANSWERS AND THE PLUGIN LETS GO OF AT ONCE came to nothing, as one the node refused did:
// the plugin's next one waits, longer each time (host.ts `letGo`, `retryAfter`). A plugin that keeps its
// subscription up asks again the moment one ends; a service that answers its query with a refusal inside a
// GraphQL answer (status 200) made that a loop as fast as the node answered, each turn a request and an event
// to every page of the app (the wallet's query asked for an account the node does not take the caller for).
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import { ClientHost, type HostDeps, KEPT_MS, toHex } from "./host";
import { memorySubscribed } from "./subscribed";
import { memoryVouches } from "./vouches";

const turns = () => new Promise((r) => setTimeout(r, 5));

/** A host with a clock and timers the test moves, and an event socket that keeps what it is sent and says what the test gives it. */
const made = () => {
    let now = 1_000_000;
    const timers: { at: number; run: () => void }[] = [];
    const messages = new WeakMap<ArrayBuffer, unknown>();
    const sockets: { onopen: ((e: unknown) => void) | null; onmessage: ((e: unknown) => void) | null; sent: any[] }[] = [];
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        token: () => "the-token",
        vouches: memoryVouches(),
        subscribed: memorySubscribed(),
        read: async () => {
            throw new Error("nothing is read in this test");
        },
        query: async () => {
            throw new Error("nothing is read in this test");
        },
        socket: {
            // A message is what the test hands over; what is sent is kept as it was given.
            codec: { pack: (request: unknown) => request, unpack: (data: ArrayBuffer) => messages.get(data), blockEvent: () => undefined },
            accountNumber: () => 1n,
            connect: () => {
                const socket = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [] as any[], send: (data: unknown) => void socket.sent.push(data), close: () => undefined };
                sockets.push(socket);
                return socket;
            },
        },
        now: () => now,
        setTimeout: (run: () => void, ms: number) => timers.push({ at: now + ms, run }),
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as { hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
    inner.answer = () => undefined;
    let last = 100;
    const call = (method: string, args: unknown, id = ++last) => {
        inner.hostCall({ id, from: "tokens", app: "tokens", origin: "tokens", root: 7, notification: false, confirm: false, method, json: JSON.stringify(args) } as unknown as HostCall);
        return id;
    };
    /**
     * The plugin dropped the stream of call `id`, AS THE BROKER SAYS IT (rust/psibase_broker wasm.rs `host_call`): a
     * notification with the call's own id, whose empty body the broker has no shape for and calls unreadable.
     */
    const dropped = (id: number) =>
        inner.hostCall({ id, from: "tokens", app: "tokens", origin: "tokens", root: 7, notification: true, confirm: false, method: "cancelled", json: '{"unreadable":"no method cancelled"}' } as unknown as HostCall);
    /** What the socket was told to stop. */
    const stopped = () => sockets.flatMap((s) => s.sent.filter((m) => m.unsubscribe).flatMap((m) => m.unsubscribe as number[]));
    /** The subscriptions the socket was asked for so far. */
    const asked = () => sockets.flatMap((s) => s.sent.filter((m) => m.query).map((m) => m.query.sub as number));
    /** The clock moves on by `ms`, and the timers due by then run. */
    const pass = async (ms: number) => {
        now += ms;
        for (const due of timers.filter((t) => t.at <= now)) {
            timers.splice(timers.indexOf(due), 1);
            due.run();
        }
        await turns();
    };
    const said = (message: unknown) => {
        const data = new ArrayBuffer(1);
        messages.set(data, message);
        sockets[sockets.length - 1].onmessage!({ data });
    };
    return { call, dropped, stopped, asked, pass, said, sockets, timers };
};

const request = { content_type: "application/graphql", body: toHex(new TextEncoder().encode("{ wallet }")) };
/** The service's refusal as a GraphQL answer: status 200. */
const refusal = new TextEncoder().encode('{"errors":[{"message":"permission denied"}]}');

describe("a subscription that is answered and let go of at once (host.ts `letGo`)", () => {
    it("counts as failed: the plugin's next one is not asked of the node at once, and each turn waits longer", async () => {
        const h = made();
        const first = h.call("subscribe", { request });
        await turns();
        h.sockets[0].onopen!({});
        h.said({ type: "subscribed", block: 10 });
        expect(h.asked()).toEqual([1]);
        // The node answers (200, the refusal inside); the plugin cannot read it, lets go and subscribes again at once.
        let turn = first;
        const waits: number[] = [];
        for (let sub = 1; sub <= 4; ++sub) {
            h.said({ type: "result", sub, block: 10, status: 200, body: refusal });
            h.dropped(turn);
            turn = h.call("subscribe", { request });
            await turns();
            // NOT ASKED YET: that is the whole of it. (A hundred more turns of the page change nothing.)
            expect(h.asked()).toEqual(Array.from({ length: sub }, (_, i) => i + 1));
            let waited = 0;
            while (h.asked().length === sub && waited < 120_000) {
                await h.pass(500);
                waited += 500;
            }
            waits.push(waited);
        }
        expect(waits).toEqual([2000, 4000, 8000, 16000]);
        // AND EACH ONE DROPPED IS STOPPED AT THE NODE (the socket is told, once for each): none stays open on it.
        expect(h.stopped()).toHaveLength(4);
    });
    it("one that was kept is not: the next is asked at once, and what failed before is forgotten", async () => {
        const h = made();
        const first = h.call("subscribe", { request });
        await turns();
        h.sockets[0].onopen!({});
        h.said({ type: "subscribed", block: 10 });
        h.said({ type: "result", sub: 1, block: 10, status: 200, body: refusal });
        h.dropped(first);
        const second = h.call("subscribe", { request });
        await h.pass(2000);
        expect(h.asked()).toEqual([1, 2]);
        // This one is of use: the plugin keeps it, and lets go of it later (its query changed).
        h.said({ type: "result", sub: 2, block: 11, status: 200, body: new TextEncoder().encode("{}") });
        await h.pass(KEPT_MS);
        h.dropped(second);
        h.call("subscribe", { request });
        await turns();
        expect(h.asked()).toEqual([1, 2, 3]);
    });
});
