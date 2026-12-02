// The connection opened AHEAD of the first subscription (`prepare`): what
// it may and may not do before a subscription takes it.
import { describe, expect, it } from "vitest";

import { PREPARED_MS, type SocketLike, type SocketState, createEventSocket } from "./events";

type Fake = SocketLike & { sent: unknown[]; closed: boolean };

const setup = () => {
    const made: Fake[] = [];
    const timers: { run: () => void; ms: number }[] = [];
    const states: SocketState[] = [];
    const ended: string[] = [];
    const socket = createEventSocket(
        {
            // What is sent is kept as it was given: the packing is the codec's own test.
            codec: { pack: (request: unknown) => request, unpack: () => ({ type: "subscribed" }), blockEvent: () => undefined } as never,
            accountNumber: () => 1n,
            connect: () => {
                const fake: Fake = {
                    binaryType: "",
                    onopen: null,
                    onmessage: null,
                    onclose: null,
                    onerror: null,
                    sent: [],
                    closed: false,
                    send: (data: unknown) => void fake.sent.push(data),
                    close: () => void (fake.closed = true),
                } as Fake;
                made.push(fake);
                return fake;
            },
            token: () => "the-token",
            setTimeout: (run, ms) => timers.push({ run, ms }),
            random: () => 0,
        },
        { state: (s) => states.push(s), head: () => undefined, answer: () => undefined, events: () => undefined, ended: (_sub, reason) => ended.push(reason) },
    );
    return { socket, made, timers, states, ended };
};

describe("a connection opened ahead of the first subscription", () => {
    it("says nothing to the node and tells no state until a subscription takes it", () => {
        const { socket, made, states } = setup();
        socket.prepare();
        expect(made.length).toBe(1);
        made[0].onopen!({});
        expect(made[0].sent).toEqual([]);
        expect(states).toEqual([]);
    });

    it("taken already open: the token and the query go at once, on that connection, and no second one is made", () => {
        const { socket, made, states } = setup();
        socket.prepare();
        made[0].onopen!({});
        socket.subscribe(7, "tokens2", "{ q }");
        expect(made.length).toBe(1);
        expect(states).toEqual([{ status: "connecting" }]);
        expect(made[0].sent.length).toBe(2);
        expect((made[0].sent[0] as { token: string }).token).toBe("the-token");
        expect((made[0].sent[1] as { query: { sub: number; body: string } }).query).toMatchObject({ sub: 7, body: "{ q }" });
    });

    it("taken before it opened: everything goes when it opens, once", () => {
        const { socket, made } = setup();
        socket.prepare();
        socket.subscribe(7, "tokens2", "{ q }");
        expect(made.length).toBe(1);
        expect(made[0].sent).toEqual([]);
        made[0].onopen!({});
        expect(made[0].sent.length).toBe(2);
    });

    it("one that closed before it was taken is forgotten: the subscription makes its own, and nothing was told", () => {
        const { socket, made, states, ended } = setup();
        socket.prepare();
        made[0].onclose!({ code: 1006 });
        expect(states).toEqual([]);
        socket.subscribe(7, "tokens2", "{ q }");
        expect(made.length).toBe(2);
        expect(ended).toEqual([]);
        made[1].onopen!({});
        expect(made[1].sent.length).toBe(2);
    });

    it("one nobody took in time is closed, and its close is nobody's loss", () => {
        const { socket, made, timers, states, ended } = setup();
        socket.prepare();
        made[0].onopen!({});
        const timer = timers.find((t) => t.ms === PREPARED_MS)!;
        timer.run();
        expect(made[0].closed).toBe(true);
        expect(made[0].onclose).toBe(null);
        expect(states).toEqual([]);
        expect(ended).toEqual([]);
        // A later subscription connects as if nothing had been prepared.
        socket.subscribe(7, "tokens2", "{ q }");
        expect(made.length).toBe(2);
    });

    it("the timer of one that WAS taken does nothing to the live connection", () => {
        const { socket, made, timers } = setup();
        socket.prepare();
        socket.subscribe(7, "tokens2", "{ q }");
        made[0].onopen!({});
        timers.find((t) => t.ms === PREPARED_MS)!.run();
        expect(made[0].closed).toBe(false);
        expect(made[0].onclose).not.toBe(null);
    });

    it("is not opened twice, nor once the socket has started, nor after stop; stop closes it", () => {
        const { socket, made } = setup();
        socket.prepare();
        socket.prepare();
        expect(made.length).toBe(1);
        socket.stop();
        expect(made[0].closed).toBe(true);
        socket.prepare();
        expect(made.length).toBe(1);
        const other = setup();
        other.socket.start();
        other.socket.prepare();
        expect(other.made.length).toBe(1);
    });
});
