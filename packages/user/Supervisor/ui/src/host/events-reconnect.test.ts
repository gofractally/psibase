// The event socket made again for a NEW TOKEN (`reconnect`): that is not a
// failure of the connection, and nobody is told that something was lost.
// And WHEN IT SAYS `live`: when the node says the socket is subscribed, and
// not when the node merely answers (it answers a socket it will not keep too).
import { describe, expect, it } from "vitest";

import { type SocketLike, type SocketState, createEventSocket } from "./events";

type Fake = SocketLike & { sent: any[]; closed: boolean };

const setup = () => {
    const made: Fake[] = [];
    const timers: { run: () => void; ms: number }[] = [];
    const states: SocketState[] = [];
    const ended: string[] = [];
    const answers: string[] = [];
    let token = "first";
    /** What whoever is told of an ended subscription does in the same turn. */
    const then: { onEnded?: (sub: number) => void } = {};
    /** What the played bytes of a message stand for; bytes that stand for nothing are the node's word that the socket is subscribed. */
    const messages = new WeakMap<object, unknown>();
    const socket = createEventSocket(
        {
            // What is sent is kept as it was given: the packing is the codec's own test.
            codec: { pack: (request: unknown) => request, unpack: (data: ArrayBuffer) => messages.get(data) ?? { type: "subscribed", block: 0 }, blockEvent: () => undefined } as never,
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
            answer: (sub, block) => void answers.push(`${sub} at ${block}`),
            events: () => undefined,
            ended: (sub, reason) => {
                ended.push(`${sub} ${reason}`);
                then.onEnded?.(sub);
            },
        },
    );
    /** A connection that is open and that the node said is subscribed: the socket is live. */
    const live = (fake: Fake) => {
        fake.onopen!({});
        fake.onmessage!({ data: new ArrayBuffer(1) });
    };
    /** The node says `message` on `fake`. */
    const say = (fake: Fake, message: unknown) => {
        const data = new ArrayBuffer(1);
        messages.set(data, message);
        fake.onmessage!({ data });
    };
    /** The node's answer to the query of `sub`, as of `block`. */
    const answer = (fake: Fake, sub: number, block: number) => say(fake, { type: "result", sub, block, status: 200, body: new Uint8Array([1]) });
    return { socket, made, timers, states, ended, answers, then, setToken: (t: string) => (token = t), live, say, answer };
};

/** What a node at its limit of subscribers closes a socket with, and what the host says of it. */
const FULL = { code: 1013, reason: "too many subscribers" };
const NO_PLACE = "no-place: the node is busy (too many subscribers): what is shown is not live";

describe("the event socket made again for a new token", () => {
    it("closes the connection that was told the old token and makes another AT ONCE, which says the new one: no pause, and the state told is `connecting`, never `stale`", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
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
        s.socket.subscribe(1, "tokens", "{ q }");
        s.live(s.made[0]);
        s.then.onEnded = (sub) => sub === 1 && s.socket.subscribe(2, "tokens", "{ q }");
        s.socket.reconnect("the sign-in was renewed");
        expect(s.ended).toEqual(["1 lost: the sign-in was renewed"]);
        s.made[1].onopen!({});
        expect(s.made[1].sent.map((m) => m.query?.sub).filter(Boolean)).toEqual([2]);
    });

    it("is not counted as a failure: the pause after a real drop that follows is the first one's (1 s), not a longer one", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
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
        s.socket.subscribe(1, "tokens", "{ q }");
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
        s.socket.subscribe(1, "tokens", "{ q }");
        s.live(s.made[0]);
        s.then.onEnded = (sub) => sub === 1 && s.socket.subscribe(2, "tokens", "{ q }");
        s.made[0].onclose!({ code: 1006 });
        expect(s.states.at(-1)?.status).toBe("stale");
        s.timers[0].run();
        s.made[1].onopen!({});
        expect(s.made[1].sent.map((m) => m.query?.sub).filter(Boolean)).toEqual([2]);
    });
});

describe("when the event socket says `live`", () => {
    it("an answer does not say it (the node answers a socket it will not keep too); the node's word that the socket is subscribed does, once", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.answer(s.made[0], 1, 7);
        // The answer is passed on as ever: it stands, whatever becomes of the connection.
        expect(s.answers).toEqual(["1 at 7"]);
        expect(s.states).toEqual([{ status: "connecting" }]);
        s.say(s.made[0], { type: "subscribed", block: 7 });
        expect(s.states).toEqual([{ status: "connecting" }, { status: "live" }]);
        // (Said when it becomes true, not with each message after.)
        s.say(s.made[0], { type: "subscribed", block: 8 });
        s.answer(s.made[0], 1, 8);
        expect(s.states).toEqual([{ status: "connecting" }, { status: "live" }]);
    });

    it("a node at its limit answers and then closes with 1013: `live` is never said, the state goes from `connecting` to `not live`", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.answer(s.made[0], 1, 7);
        s.made[0].onclose!(FULL);
        expect(s.states).toEqual([{ status: "connecting" }, { status: "not live", reason: NO_PLACE }]);
        // What was subscribed ends with that reason: its answer stands as a snapshot.
        expect(s.answers).toEqual(["1 at 7"]);
        expect(s.ended).toEqual([`1 ${NO_PLACE}`]);
    });

    it("a connection on which no query was asked (the head alone) is `live` when the node says it is subscribed: the block's subscription is one", () => {
        const s = setup();
        s.socket.start();
        s.made[0].onopen!({});
        expect(s.states).toEqual([{ status: "connecting" }]);
        s.say(s.made[0], { type: "subscribed", block: 3 });
        expect(s.states).toEqual([{ status: "connecting" }, { status: "live" }]);
    });

    it("the node's close for having no place is not a failure of the connection: the pause after a drop that follows is the first one's (1 s)", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.answer(s.made[0], 1, 7);
        s.made[0].onclose!(FULL);
        s.timers.at(-1)!.run();
        s.made[1].onopen!({});
        s.made[1].onclose!({ code: 1006 });
        expect(s.timers.at(-1)!.ms).toBe(1000);
    });

    it("a connection the node said is subscribed ends the count of failures: the pause after its drop is the first one's again", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onclose!({ code: 1006 });
        s.timers.at(-1)!.run();
        s.made[1].onclose!({ code: 1006 });
        expect(s.timers.map((t) => t.ms)).toEqual([1000, 2000]);
        s.timers.at(-1)!.run();
        s.live(s.made[2]);
        s.made[2].onclose!({ code: 1006 });
        expect(s.timers.map((t) => t.ms)).toEqual([1000, 2000, 1000]);
    });
});
