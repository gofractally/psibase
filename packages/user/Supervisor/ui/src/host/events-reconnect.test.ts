// The event socket made again for a NEW TOKEN (`reconnect`): that is not a
// failure of the connection, and nobody is told that something was lost.
// And WHEN IT SAYS `live`: when the node says the socket is subscribed, and
// not when the node merely answers (it answers a socket it will not keep too).
// And AT A NODE THAT HAS NO PLACE (1013): nothing is scheduled, the state
// stays `not live`, and the node is asked again at a person's moment only
// (`moment`), not sooner than the floor after it last said so.
import { describe, expect, it } from "vitest";

import { NO_PLACE_FLOOR_MS, type SocketLike, type SocketState, createEventSocket } from "./events";

type Fake = SocketLike & { sent: any[]; closed: boolean };

const setup = () => {
    const made: Fake[] = [];
    const timers: { run: () => void; ms: number }[] = [];
    const states: SocketState[] = [];
    const ended: string[] = [];
    const answers: string[] = [];
    let token = "first";
    /** The host's clock: it moves only where a test moves it, and nothing runs because it moved. */
    const clock = { now: 1_000_000 };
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
            now: () => clock.now,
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
    /** A node at its limit: the query of `sub` is asked on the first connection, answered, and the connection closed with 1013. */
    const turnedAway = (sub = 1) => {
        socket.subscribe(sub, "tokens", "{ q }");
        made[0].onopen!({});
        answer(made[0], sub, 7);
        made[0].onclose!(FULL);
    };
    /** The queries asked on `fake`, by their numbers. */
    const asked = (fake: Fake) => fake.sent.map((m) => m.query?.sub).filter(Boolean);
    return { socket, made, timers, states, ended, answers, then, clock, setToken: (t: string) => (token = t), live, say, answer, turnedAway, asked };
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
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.made[1].onopen!({});
        s.made[1].onclose!({ code: 1006 });
        expect(s.timers.map((t) => t.ms)).toEqual([1000]);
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

describe("the event socket at a node that has no place (it answers, then closes with 1013)", () => {
    const NOT_LIVE = [{ status: "connecting" }, { status: "not live", reason: NO_PLACE }];
    const PQL = { target: "/pql", contentType: "application/octet-stream" };

    it("after the close NOTHING is scheduled, and no connection is made while nothing happens: not as time passes, and not when a plugin subscribes again to what that close ended", () => {
        const s = setup();
        s.turnedAway();
        expect(s.timers).toEqual([]);
        expect(s.made.length).toBe(1);
        // A plugin asks again at once (it may): held for the next connection, and that is all.
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += 60 * 60_000;
        s.socket.subscribe(3, "tokens", "{ q }");
        s.socket.unsubscribe(3);
        s.socket.subscribe(4, "tokens", "{ q }");
        expect(s.timers).toEqual([]);
        expect(s.made.length).toBe(1);
        expect(s.states).toEqual(NOT_LIVE);
    });

    it("a node that closes AT ONCE, with no answer, is not asked at once by the plugin that subscribes again in the same turn: no connection, round after round", () => {
        const s = setup();
        s.then.onEnded = (sub) => s.socket.subscribe(sub + 1, "tokens", "{ q }");
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onclose!(FULL);
        expect(s.ended).toEqual([`1 ${NO_PLACE}`]);
        expect(s.made.length).toBe(1);
        // The next attempt (a moment's) asks it, and ends the same way: again no connection of the plugin's making.
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.made[1].onopen!({});
        expect(s.asked(s.made[1])).toEqual([2]);
        s.made[1].onclose!(FULL);
        expect(s.made.length).toBe(2);
        expect(s.timers).toEqual([]);
    });

    it("INSIDE THE FLOOR a subscription to anything but what the node's close ended connects at once: another service's query, and the same service's other query; with it goes what is held", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += 1000;
        s.socket.subscribe(3, "symbol", "{ q }");
        expect(s.made.length).toBe(2);
        expect(s.timers).toEqual([]);
        expect(s.states).toEqual(NOT_LIVE);
        s.made[1].onopen!({});
        expect(s.asked(s.made[1])).toEqual([2, 3]);
        s.answer(s.made[1], 3, 9);
        s.made[1].onclose!(FULL);
        // Ended by this close: its plugin's next subscription to it is held like the other's.
        s.socket.subscribe(4, "symbol", "{ q }");
        s.socket.subscribe(5, "tokens", "{ q }");
        expect(s.made.length).toBe(2);
        // The same service asks ANOTHER query (its view changed): that one has no answer.
        s.socket.subscribe(6, "tokens", "{ other }");
        expect(s.made.length).toBe(3);
        expect(s.timers).toEqual([]);
    });

    it("what the close ended is told apart from what is asked now by the bytes of a packed query (not by their length alone, and not by how they begin) and by each part of the door", () => {
        const s = setup();
        /** The connection number `n` opens and the node closes it for having no place. */
        const refuse = (n: number) => {
            s.made[n].onopen!({});
            s.made[n].onclose!(FULL);
        };
        s.socket.subscribe(1, "tokens", new Uint8Array([1, 2, 3]), PQL);
        refuse(0);
        // The same bytes at the same door: held.
        s.socket.subscribe(2, "tokens", new Uint8Array([1, 2, 3]), PQL);
        expect(s.made.length).toBe(1);
        // Other bytes of the same length.
        s.socket.subscribe(3, "tokens", new Uint8Array([1, 2, 4]), PQL);
        expect(s.made.length).toBe(2);
        refuse(1);
        // The same bytes and more after them.
        s.socket.subscribe(4, "tokens", new Uint8Array([1, 2, 4, 5]), PQL);
        expect(s.made.length).toBe(3);
        refuse(2);
        // The same bytes at another door of the same type.
        s.socket.subscribe(5, "tokens", new Uint8Array([1, 2, 4, 5]), { ...PQL, target: "/other" });
        expect(s.made.length).toBe(4);
        refuse(3);
        // The same bytes at that door as another type.
        s.socket.subscribe(6, "tokens", new Uint8Array([1, 2, 4, 5]), { target: "/other", contentType: "application/x-other" });
        expect(s.made.length).toBe(5);
        expect(s.timers).toEqual([]);
    });

    it("AT THE CLOSE ITSELF a plugin that, told its subscription ended, asks ANOTHER query in the same turn has it asked at once; `not live` is said all the same", () => {
        const s = setup();
        s.then.onEnded = (sub) => sub === 1 && s.socket.subscribe(2, "tokens", "{ other }");
        s.turnedAway();
        expect(s.made.length).toBe(2);
        expect(s.states).toEqual(NOT_LIVE);
        s.made[1].onopen!({});
        expect(s.asked(s.made[1])).toEqual([2]);
        expect(s.timers).toEqual([]);
    });

    it("INSIDE THE FLOOR a page that connects is served at once (it has nothing to show yet): one connection, and none more while that attempt is under way", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += 1000;
        s.socket.moment(true);
        expect(s.made.length).toBe(2);
        s.socket.moment(true);
        s.socket.subscribe(3, "symbol", "{ q }");
        expect(s.made.length).toBe(2);
        expect(s.timers).toEqual([]);
        expect(s.states).toEqual(NOT_LIVE);
        s.made[1].onopen!({});
        expect(s.asked(s.made[1])).toEqual([2, 3]);
    });

    it("INSIDE THE FLOOR a moment that would only ask again what the node was asked (a page's call) makes no connection AND SCHEDULES NONE (the floor is a bound, not a timer): the floor over, nothing happens by itself, and the next such moment connects", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += NO_PLACE_FLOOR_MS - 1;
        s.socket.moment();
        s.socket.moment();
        expect(s.made.length).toBe(1);
        expect(s.timers).toEqual([]);
        s.clock.now += 10 * 60_000;
        expect(s.made.length).toBe(1);
        expect(s.timers).toEqual([]);
        s.socket.moment();
        expect(s.made.length).toBe(2);
    });

    it("a moment after the floor makes ONE connection, which asks again what is subscribed to; the state stays `not live` (no `connecting`) until the node says it is subscribed", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        expect(s.made.length).toBe(2);
        expect(s.timers).toEqual([]);
        expect(s.states).toEqual(NOT_LIVE);
        s.made[1].onopen!({});
        expect(s.made[1].sent[0].token).toBe("first");
        expect(s.asked(s.made[1])).toEqual([2]);
        // Answered: still not live. An answer is what a node with no place gives too.
        s.answer(s.made[1], 2, 9);
        expect(s.answers).toEqual(["1 at 7", "2 at 9"]);
        expect(s.states).toEqual(NOT_LIVE);
        s.say(s.made[1], { type: "subscribed", block: 9 });
        expect(s.states).toEqual([...NOT_LIVE, { status: "live" }]);
    });

    it("a second moment while the attempt is under way makes no second connection", () => {
        const s = setup();
        s.turnedAway();
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.made[1].onopen!({});
        s.socket.moment();
        expect(s.made.length).toBe(2);
    });

    it("the node still has no place at the attempt: what was asked is answered (a new snapshot) and ended again, `not live` is NOT said a second time, and the floor counts from this close", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.made[1].onopen!({});
        s.answer(s.made[1], 2, 9);
        s.clock.now += 2000;
        s.made[1].onclose!(FULL);
        expect(s.answers).toEqual(["1 at 7", "2 at 9"]);
        expect(s.ended).toEqual([`1 ${NO_PLACE}`, `2 ${NO_PLACE}`]);
        expect(s.states).toEqual(NOT_LIVE);
        expect(s.timers).toEqual([]);
        // (From the FIRST close the floor would be over by now.)
        s.clock.now += NO_PLACE_FLOOR_MS - 1;
        s.socket.moment();
        expect(s.made.length).toBe(2);
        s.clock.now += 1;
        s.socket.moment();
        expect(s.made.length).toBe(3);
    });

    it("the node closes with another reason at the attempt: that is another state, and it is said", () => {
        const s = setup();
        s.turnedAway();
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.made[1].onopen!({});
        s.made[1].onclose!({ code: 1013, reason: "going down" });
        expect(s.states).toEqual([...NOT_LIVE, { status: "not live", reason: "no-place: the node is busy (going down): what is shown is not live" }]);
    });

    it("the node has a place again: `live`; a moment then does nothing; and when it is turned away later, `not live` is said again and what it was asked on that connection is held", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.live(s.made[1]);
        expect(s.states).toEqual([...NOT_LIVE, { status: "live" }]);
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.socket.moment(true);
        expect(s.made.length).toBe(2);
        s.made[1].onclose!(FULL);
        expect(s.states).toEqual([...NOT_LIVE, { status: "live" }, { status: "not live", reason: NO_PLACE }]);
        s.socket.subscribe(3, "tokens", "{ q }");
        expect(s.made.length).toBe(2);
        expect(s.timers).toEqual([]);
    });

    it("an attempt that DROPS is a lost connection, not a full node: `stale`, its retry is scheduled with the growing pause, and neither a moment nor a new query (in the same turn, or later) makes a connection beside the timer's, which says `connecting`", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.made[1].onopen!({});
        // Told of the drop, a plugin asks something new in the same turn.
        s.then.onEnded = (sub) => sub === 2 && s.socket.subscribe(3, "symbol", "{ q }");
        s.made[1].onclose!({ code: 1006 });
        expect(s.states).toEqual([...NOT_LIVE, { status: "stale", reason: "lost: the connection dropped (1006 )".trim() }]);
        expect(s.timers.map((t) => t.ms)).toEqual([1000]);
        expect(s.made.length).toBe(2);
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.socket.moment(true);
        s.socket.subscribe(4, "names", "{ q }");
        expect(s.made.length).toBe(2);
        s.timers[0].run();
        expect(s.made.length).toBe(3);
        expect(s.states.at(-1)).toEqual({ status: "connecting" });
        s.made[2].onopen!({});
        expect(s.asked(s.made[2])).toEqual([3, 4]);
    });

    it("what an EARLIER close for having no place ended, and the last one did not (the plugin had let go of it), is not held: it has nothing to show, and is asked at once", () => {
        const s = setup();
        s.turnedAway();
        // The plugin does not ask again. The next attempt asks nothing, and the node has no place still.
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.made[1].onopen!({});
        expect(s.asked(s.made[1])).toEqual([]);
        s.made[1].onclose!(FULL);
        expect(s.made.length).toBe(2);
        s.socket.subscribe(2, "tokens", "{ q }");
        expect(s.made.length).toBe(3);
    });

    it("a connection the node closes as too slow (1008) is lost, not turned away: `stale`, and its retry is scheduled", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.live(s.made[0]);
        s.made[0].onclose!({ code: 1008, reason: "too slow" });
        expect(s.states.at(-1)).toEqual({ status: "stale", reason: "too-slow: the node closed the connection (too slow)" });
        expect(s.timers.map((t) => t.ms)).toEqual([1000]);
        s.timers[0].run();
        expect(s.made.length).toBe(2);
    });

    it("a moment where the node did not say it has no place makes nothing: before anything connected, while connecting, and while a drop's retry waits", () => {
        const s = setup();
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.socket.moment(true);
        expect(s.made.length).toBe(0);
        s.socket.subscribe(1, "tokens", "{ q }");
        s.socket.moment();
        s.socket.moment(true);
        expect(s.made.length).toBe(1);
        s.made[0].onclose!({ code: 1006 });
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.socket.moment(true);
        expect(s.made.length).toBe(1);
        expect(s.timers.map((t) => t.ms)).toEqual([1000]);
    });

    it("a clock that was set back does not hold the floor for ever: the moment connects", () => {
        const s = setup();
        s.turnedAway();
        s.clock.now -= 60 * 60_000;
        s.socket.moment();
        expect(s.made.length).toBe(2);
    });

    it("the token renewed during an attempt, and a plugin that asks something new in the same turn: ONE new connection", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.made[1].onopen!({});
        s.then.onEnded = (sub) => sub === 2 && s.socket.subscribe(3, "symbol", "{ q }");
        s.setToken("second");
        s.socket.reconnect("the sign-in was renewed");
        expect(s.made.length).toBe(3);
        s.made[2].onopen!({});
        expect(s.made[2].sent[0].token).toBe("second");
        expect(s.asked(s.made[2])).toEqual([3]);
        expect(s.states).toEqual(NOT_LIVE);
    });

    it("after `stop` neither a moment nor a new query makes a connection", () => {
        const s = setup();
        s.turnedAway();
        s.socket.stop();
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.socket.moment(true);
        s.socket.subscribe(2, "symbol", "{ q }");
        expect(s.made.length).toBe(1);
    });
});
