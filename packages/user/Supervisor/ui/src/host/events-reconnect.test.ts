// The event socket made again for a NEW TOKEN (`reconnect`): that is not a
// failure of the connection, and nobody is told that something was lost.
import { describe, expect, it } from "vitest";

import { type SocketLike, type SocketState, createEventSocket } from "./events";

type Fake = SocketLike & { sent: any[]; closed: boolean };

const setup = () => {
    const made: Fake[] = [];
    const timers: { run: () => void; ms: number }[] = [];
    const states: SocketState[] = [];
    const ended: string[] = [];
    let token = "first";
    /** What whoever is told of an ended subscription does in the same turn. */
    const then: { onEnded?: (sub: number) => void } = {};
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
            token: () => token,
            setTimeout: (run, ms) => timers.push({ run, ms }),
            random: () => 0,
        },
        {
            state: (s) => states.push(s),
            head: () => undefined,
            answer: () => undefined,
            events: () => undefined,
            ended: (sub, reason) => {
                ended.push(`${sub} ${reason}`);
                then.onEnded?.(sub);
            },
        },
    );
    /** A connection that is open and has spoken: the socket is live. */
    const live = (fake: Fake) => {
        fake.onopen!({});
        fake.onmessage!({ data: new ArrayBuffer(1) });
    };
    return { socket, made, timers, states, ended, then, setToken: (t: string) => (token = t), live };
};

describe("the event socket made again for a new token", () => {
    it("closes the connection that was told the old token and makes another AT ONCE, which says the new one: no pause, and the state told is `connecting`, never `stale`", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens2", "{ q }");
        s.live(s.made[0]);
        expect(s.states).toEqual([{ status: "connecting" }, { status: "live" }]);
        s.setToken("second");
        s.socket.reconnect("the sign-in was renewed");
        expect(s.made[0].closed).toBe(true);
        expect(s.made.length).toBe(2);
        // No timer: nothing waits before the new connection.
        expect(s.timers).toEqual([]);
        expect(s.states.slice(2)).toEqual([{ status: "connecting" }]);
        expect(s.states.some((state) => state.status === "stale")).toBe(false);
        s.live(s.made[1]);
        expect(s.made[1].sent[0].token).toBe("second");
        expect(s.states.at(-1)).toEqual({ status: "live" });
    });

    it("what was subscribed ends as lost with the reason, and a subscription asked for again IN THE SAME TURN goes with the new connection (it is not swept away with the old ones)", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens2", "{ q }");
        s.live(s.made[0]);
        s.then.onEnded = (sub) => sub === 1 && s.socket.subscribe(2, "tokens2", "{ q }");
        s.socket.reconnect("the sign-in was renewed");
        expect(s.ended).toEqual(["1 lost: the sign-in was renewed"]);
        s.made[1].onopen!({});
        expect(s.made[1].sent.map((m) => m.query?.sub).filter(Boolean)).toEqual([2]);
    });

    it("is not counted as a failure: the pause after a real drop that follows is the first one's (1 s), not a longer one", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens2", "{ q }");
        s.live(s.made[0]);
        s.socket.reconnect("the sign-in was renewed");
        s.socket.reconnect("the sign-in was renewed");
        s.live(s.made[1]);
        s.made[1].onclose!({ code: 1006 });
        expect(s.timers.map((t) => t.ms)).toEqual([1000]);
        expect(s.states.at(-1)).toEqual({ status: "stale", reason: "lost: the connection dropped (1006 )".trim() });
    });

    it("a connection that has not said who it is yet is left alone (several frames state a token one after the other: ONE new connection, which reads the token when it opens)", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens2", "{ q }");
        s.live(s.made[0]);
        s.setToken("second");
        s.socket.reconnect("the sign-in was renewed");
        s.setToken("third");
        s.socket.reconnect("the sign-in was renewed");
        expect(s.made.length).toBe(2);
        s.made[1].onopen!({});
        expect(s.made[1].sent[0].token).toBe("third");
    });

    it("a real drop tells its subscribers the same way: one that asks again in the same turn is sent on the next connection", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens2", "{ q }");
        s.live(s.made[0]);
        s.then.onEnded = (sub) => sub === 1 && s.socket.subscribe(2, "tokens2", "{ q }");
        s.made[0].onclose!({ code: 1006 });
        expect(s.states.at(-1)?.status).toBe("stale");
        s.timers[0].run();
        s.made[1].onopen!({});
        expect(s.made[1].sent.map((m) => m.query?.sub).filter(Boolean)).toEqual([2]);
    });
});
