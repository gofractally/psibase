// The event socket made again for a NEW TOKEN (`reconnect`): that is not a
// failure of the connection, and nobody is told that something was lost.
// And WHEN IT SAYS `live`: when the node says the socket is subscribed, and
// not when the node merely answers (it answers a socket it will not keep too).
// And AT A NODE THAT HAS NO PLACE (1013): the state stays `not live`; the
// one thing scheduled is a PROBE, a bare connection that asks no query
// until the node says it is subscribed; and the node is asked its queries
// again at a person's moment only (`moment`), not sooner than the floor
// after it last said so.
import { afterEach, describe, expect, it, vi } from "vitest";

import { NO_PLACE_FLOOR_MS, type SocketLike, type SocketState, createEventSocket } from "./events";
import { NO_LIVE_UPDATES, SIGN_IN_REFUSED } from "./failure";
import { CLOSE_BETWEEN_HOSTS, CLOSE_BRANCH_SWITCHED } from "../socket-closes";
import { CLOSE_TOKEN_ENDED } from "../token-ended";

type Fake = SocketLike & { sent: any[]; closed: boolean };

const setup = () => {
    const made: Fake[] = [];
    const timers: { run: () => void; ms: number }[] = [];
    const states: SocketState[] = [];
    const ended: string[] = [];
    /** The subscriptions that were told, where they ended, that no connection carried their query, by their numbers. */
    const unsent: number[] = [];
    const answers: string[] = [];
    let token = "first";
    /** The host's clock: it moves only where a test moves it, and nothing runs because it moved. */
    const clock = { now: 1_000_000 };
    /** How the probes of a node that has no place are spread (`random`): half way, 45 s. */
    const spread = { value: 0.5 };
    /** Whether a connection can be made at all. */
    const network = { down: false };
    /**
     * What whoever is told of an ended subscription does in the same turn; what the holder answers where it is
     * told that the node no longer takes the token (true: it has the token asked for again); and what whoever is
     * told the socket's state does in the same turn.
     */
    const then: { onEnded?: (sub: number) => void; onRefused?: () => boolean; onState?: (state: SocketState) => void } = {};
    /** What the played bytes of a message stand for; bytes that stand for nothing are the node's word that the socket is subscribed. */
    const messages = new WeakMap<object, unknown>();
    const socket = createEventSocket(
        {
            // What is sent is kept as it was given: the packing is the codec's own test.
            codec: { pack: (request: unknown) => request, unpack: (data: ArrayBuffer) => messages.get(data) ?? { type: "subscribed", block: 0 }, blockEvent: () => undefined } as never,
            accountNumber: () => 1n,
            connect: () => {
                if (network.down) throw new Error("no network");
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
            random: () => spread.value,
        },
        {
            state: (s) => {
                states.push(s);
                then.onState?.(s);
            },
            head: () => undefined,
            answer: (sub, block) => void answers.push(`${sub} at ${block}`),
            events: () => undefined,
            ended: (sub, reason, never) => {
                ended.push(`${sub} ${reason}`);
                if (never) unsent.push(sub);
                then.onEnded?.(sub);
            },
            refused: () => then.onRefused?.(),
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
    /** The pauses of the timers set so far, in ms. */
    const pauses = () => timers.map((t) => t.ms);
    return { socket, made, timers, pauses, states, ended, unsent, answers, then, clock, spread, network, setToken: (t: string) => (token = t), live, say, answer, turnedAway, asked };
};

/** What a node at its limit of subscribers closes a socket with, and what the host says of it. */
const FULL = { code: 1013, reason: "too many subscribers" };
const NO_PLACE = "no-place: the node is busy (too many subscribers): what is shown is not live";
/** The probe's pause as `setup` spreads it. */
const PROBE = 45_000;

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
        expect(s.pauses()).toEqual([PROBE, 1000]);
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
    const PQL = { target: "/pql", contentType: "application/x-pql" };

    it("after the close ONE thing is scheduled, the probe, and no connection is made meanwhile: not as time passes, and not when a plugin subscribes again to what that close ended (which schedules nothing either)", () => {
        const s = setup();
        s.turnedAway();
        expect(s.pauses()).toEqual([PROBE]);
        expect(s.made.length).toBe(1);
        // A plugin asks again at once (it may): held for the next connection that asks, and that is all.
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += 60 * 60_000;
        s.socket.subscribe(3, "tokens", "{ q }");
        s.socket.unsubscribe(3);
        s.socket.subscribe(4, "tokens", "{ q }");
        expect(s.pauses()).toEqual([PROBE]);
        expect(s.made.length).toBe(1);
        expect(s.states).toEqual(NOT_LIVE);
    });

    it("the probe's pause is spread from 30 s to under 60 s", () => {
        const [soonest, latest] = [setup(), setup()];
        soonest.spread.value = 0;
        soonest.turnedAway();
        expect(soonest.pauses()).toEqual([30_000]);
        latest.spread.value = 0.999;
        latest.turnedAway();
        expect(latest.pauses()).toEqual([59_970]);
    });

    it("THE PROBE IS BARE: the timer's connection says who it is and asks for the block's subscription, and sends NO query though one is held; nobody is told of it", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.timers[0].run();
        expect(s.made.length).toBe(2);
        s.made[1].onopen!({});
        expect(s.asked(s.made[1])).toEqual([]);
        expect(s.made[1].sent.length).toBe(1);
        expect(s.made[1].sent[0].token).toBe("first");
        expect(s.made[1].sent[0].subscribe.length).toBe(1);
        expect(s.states).toEqual(NOT_LIVE);
    });

    it("a probe the node has no place for asked nothing: nothing is ended again, nobody is told (whatever the node's reason this time), the next probe is scheduled, and the floor is where it was", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += PROBE;
        s.timers[0].run();
        s.made[1].onopen!({});
        s.made[1].onclose!({ code: 1013, reason: "going down" });
        expect(s.ended).toEqual([`1 ${NO_PLACE}`]);
        expect(s.states).toEqual(NOT_LIVE);
        expect(s.pauses()).toEqual([PROBE, PROBE]);
        // The floor counts from the close of the connection that had asked: it is over, and a call's moment asks.
        s.socket.moment();
        expect(s.made.length).toBe(3);
        s.made[2].onopen!({});
        expect(s.asked(s.made[2])).toEqual([2]);
    });

    it("a probe the node SUBSCRIBES: everything subscribed to is asked THEN and not before, the state is `live`, and from there it is a connection like any other", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.timers[0].run();
        s.made[1].onopen!({});
        expect(s.asked(s.made[1])).toEqual([]);
        s.say(s.made[1], { type: "subscribed", block: 9 });
        expect(s.asked(s.made[1])).toEqual([2]);
        expect(s.states).toEqual([...NOT_LIVE, { status: "live" }]);
        // A subscription made now is asked at once; a close for no place ends what was asked, and is told.
        s.socket.subscribe(3, "symbol", "{ q }");
        expect(s.asked(s.made[1])).toEqual([2, 3]);
        s.made[1].onclose!(FULL);
        expect(s.ended).toEqual([`1 ${NO_PLACE}`, `2 ${NO_PLACE}`, `3 ${NO_PLACE}`]);
        expect(s.states.at(-1)).toEqual({ status: "not live", reason: NO_PLACE });
    });

    it("a probe that is LOST on the way (it drops, or cannot be made) is like one turned away: no `stale`, nothing ended, no drop's retry, the next probe scheduled", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.timers[0].run();
        s.made[1].onclose!({ code: 1006 });
        expect(s.states).toEqual(NOT_LIVE);
        expect(s.ended).toEqual([`1 ${NO_PLACE}`]);
        expect(s.pauses()).toEqual([PROBE, PROBE]);
        s.network.down = true;
        s.timers[1].run();
        expect(s.states).toEqual(NOT_LIVE);
        expect(s.ended).toEqual([`1 ${NO_PLACE}`]);
        expect(s.pauses()).toEqual([PROBE, PROBE, PROBE]);
    });

    it("a moment while a probe is under way TAKES ITS CONNECTION OVER, no second one is made: what is subscribed to is asked on it at once (it is open), and it is a moment's connection from there: its close for no place ends what was asked, counts for the floor and schedules the next probe", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.timers[0].run();
        s.made[1].onopen!({});
        s.socket.moment(true);
        expect(s.made.length).toBe(2);
        expect(s.asked(s.made[1])).toEqual([2]);
        // (Taken over: another moment makes nothing more of it.)
        s.socket.moment(true);
        expect(s.asked(s.made[1])).toEqual([2]);
        s.clock.now += 5000;
        s.made[1].onclose!(FULL);
        expect(s.ended).toEqual([`1 ${NO_PLACE}`, `2 ${NO_PLACE}`]);
        expect(s.pauses()).toEqual([PROBE, PROBE]);
        s.clock.now += NO_PLACE_FLOOR_MS - 1;
        s.socket.moment();
        expect(s.made.length).toBe(2);
        s.clock.now += 1;
        s.socket.moment();
        expect(s.made.length).toBe(3);
    });

    it("a probe taken over BEFORE IT OPENED (a call's moment, the floor over) asks what is subscribed to when it opens", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += PROBE;
        s.timers[0].run();
        s.socket.moment();
        expect(s.made.length).toBe(2);
        s.made[1].onopen!({});
        expect(s.asked(s.made[1])).toEqual([2]);
    });

    it("while a probe is under way a subscription to what the close ended is NOT asked on it (the probe stays bare); one to anything else takes the probe over: asked at once, with what is held, on that connection", () => {
        const s = setup();
        s.turnedAway();
        s.timers[0].run();
        s.made[1].onopen!({});
        s.socket.subscribe(2, "tokens", "{ q }");
        expect(s.asked(s.made[1])).toEqual([]);
        s.socket.subscribe(3, "symbol", "{ q }");
        expect(s.made.length).toBe(2);
        expect(s.asked(s.made[1])).toEqual([2, 3]);
        // And where the probe has not opened yet: when it opens.
        const t = setup();
        t.turnedAway();
        t.timers[0].run();
        t.socket.subscribe(2, "symbol", "{ q }");
        expect(t.made.length).toBe(2);
        t.made[1].onopen!({});
        expect(t.asked(t.made[1])).toEqual([2]);
    });

    it("the probe's timer makes nothing while a connection is under way, nor when a later close scheduled another: only the last one scheduled probes", () => {
        const s = setup();
        s.turnedAway();
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        // A moment's connection is under way.
        s.timers[0].run();
        expect(s.made.length).toBe(2);
        // It is turned away: that close schedules the next probe, in place of the one before.
        s.made[1].onopen!({});
        s.made[1].onclose!(FULL);
        expect(s.pauses()).toEqual([PROBE, PROBE]);
        s.timers[0].run();
        expect(s.made.length).toBe(2);
        s.timers[1].run();
        expect(s.made.length).toBe(3);
    });

    it("the token renewed while a probe is open: the probe is let go (it said the old one) with nothing ended and nobody told, and the next probe is scheduled and says the new one", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.timers[0].run();
        s.made[1].onopen!({});
        s.setToken("second");
        s.socket.reconnect("the sign-in was renewed");
        expect(s.made[1].closed).toBe(true);
        expect(s.made.length).toBe(2);
        expect(s.ended).toEqual([`1 ${NO_PLACE}`]);
        expect(s.states).toEqual(NOT_LIVE);
        expect(s.pauses()).toEqual([PROBE, PROBE]);
        s.timers[1].run();
        s.made[2].onopen!({});
        expect(s.made[2].sent[0].token).toBe("second");
        expect(s.asked(s.made[2])).toEqual([]);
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
    });

    it("INSIDE THE FLOOR a subscription to anything but what the node's close ended connects at once: another service's query, and the same service's other query; with it goes what is held", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += 1000;
        s.socket.subscribe(3, "symbol", "{ q }");
        expect(s.made.length).toBe(2);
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
    });

    it("AT THE CLOSE ITSELF a plugin that, told its subscription ended, asks ANOTHER query in the same turn has it asked at once; `not live` is said all the same", () => {
        const s = setup();
        s.then.onEnded = (sub) => sub === 1 && s.socket.subscribe(2, "tokens", "{ other }");
        s.turnedAway();
        expect(s.made.length).toBe(2);
        expect(s.states).toEqual(NOT_LIVE);
        s.made[1].onopen!({});
        expect(s.asked(s.made[1])).toEqual([2]);
    });

    it("INSIDE THE FLOOR a page that connects is served at once (it has nothing to show yet): one connection, and none more for a new query while that attempt is under way", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += 1000;
        s.socket.moment(true);
        expect(s.made.length).toBe(2);
        s.socket.subscribe(3, "symbol", "{ q }");
        expect(s.made.length).toBe(2);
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
        // (Nothing but the probe of the close itself.)
        expect(s.pauses()).toEqual([PROBE]);
        s.clock.now += 10 * 60_000;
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
        // (It asked at its opening: nothing is asked a second time at that word. Only a probe asks then.)
        expect(s.asked(s.made[1])).toEqual([2]);
    });

    it("a moment while an attempt that asks is under way makes nothing of it: what is subscribed to is asked ONCE on that connection, at its opening", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.made[1].onopen!({});
        s.socket.moment();
        s.socket.moment(true);
        expect(s.asked(s.made[1])).toEqual([2]);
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
        // (Nothing is asked a second time on the connection the node keeps.)
        expect(s.asked(s.made[1])).toEqual([2]);
        s.made[1].onclose!(FULL);
        expect(s.states).toEqual([...NOT_LIVE, { status: "live" }, { status: "not live", reason: NO_PLACE }]);
        s.socket.subscribe(3, "tokens", "{ q }");
        expect(s.made.length).toBe(2);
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
        expect(s.pauses()).toEqual([PROBE, 1000]);
        expect(s.made.length).toBe(2);
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.socket.moment(true);
        s.socket.subscribe(4, "names", "{ q }");
        // (Nor does the probe that was scheduled: it probes only a node whose last word is that it has no place.)
        s.timers[0].run();
        expect(s.made.length).toBe(2);
        s.timers[1].run();
        expect(s.made.length).toBe(3);
        expect(s.states.at(-1)).toEqual({ status: "connecting" });
        s.made[2].onopen!({});
        expect(s.asked(s.made[2])).toEqual([3, 4]);
    });

    it("WHAT THE NODE WAS ASKED and the plugin LET GO OF BEFORE THE CLOSE for having no place (its service refused it, say) is held when it is subscribed to again, by whoever and whenever: no connection; it goes with the next one that asks", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.socket.unsubscribe(1);
        s.made[0].onclose!(FULL);
        expect(s.ended).toEqual([]);
        s.socket.subscribe(2, "tokens", "{ q }");
        expect(s.made.length).toBe(1);
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.made[1].onopen!({});
        expect(s.asked(s.made[1])).toEqual([2]);
    });

    it("what the node was asked on an EARLIER connection it closed for having no place is held too, though the last such close ended nothing (the plugin had let go of it); another query of that service is asked at once", () => {
        const s = setup();
        s.turnedAway();
        // The plugin does not ask again. The next attempt asks nothing, and the node has no place still.
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.made[1].onopen!({});
        s.made[1].onclose!(FULL);
        s.socket.subscribe(2, "tokens", "{ q }");
        expect(s.made.length).toBe(2);
        s.socket.subscribe(3, "tokens", "{ other }");
        expect(s.made.length).toBe(3);
    });

    it("what the node was asked on an ATTEMPT SINCE (a new query's connection) and the plugin let go of before that attempt's close is held", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "symbol", "{ q }");
        expect(s.made.length).toBe(2);
        s.made[1].onopen!({});
        s.socket.unsubscribe(2);
        s.made[1].onclose!(FULL);
        s.socket.subscribe(3, "symbol", "{ q }");
        expect(s.made.length).toBe(2);
    });

    it("what a close for having no place ended BEFORE IT WAS SENT (the node closed a connection that had not opened) is held", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onclose!(FULL);
        s.socket.subscribe(2, "tokens", "{ q }");
        expect(s.made.length).toBe(1);
    });

    it("THE RECORD IS OF THE TIME THE NODE HAS NO PLACE. What it was asked before a connection DROPPED is not held", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.socket.unsubscribe(1);
        s.made[0].onclose!({ code: 1006 });
        // The drop's retry asks nothing (nothing is subscribed to), and the node has no place for it.
        s.timers[0].run();
        s.made[1].onopen!({});
        s.made[1].onclose!(FULL);
        s.socket.subscribe(2, "tokens", "{ q }");
        expect(s.made.length).toBe(3);
    });

    it("nor is what it was asked on a connection IT KEPT and the plugin let go of there: asked before the node said that connection is subscribed, or after; when it turns that connection away later, each is asked at once", () => {
        const [before, after] = [setup(), setup()];
        before.socket.subscribe(1, "tokens", "{ q }");
        before.live(before.made[0]);
        before.socket.unsubscribe(1);
        before.made[0].onclose!(FULL);
        before.socket.subscribe(2, "tokens", "{ q }");
        expect(before.made.length).toBe(2);
        after.socket.start();
        after.live(after.made[0]);
        after.socket.subscribe(1, "tokens", "{ q }");
        after.socket.unsubscribe(1);
        after.made[0].onclose!(FULL);
        after.socket.subscribe(2, "tokens", "{ q }");
        expect(after.made.length).toBe(2);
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

    it("a moment where the node did not say it has no place makes nothing: before anything connected (no connection), on a first connection that is open and not yet subscribed (nothing is asked again), and while a drop's retry waits (no connection beside the timer's)", () => {
        const s = setup();
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.socket.moment(true);
        expect(s.made.length).toBe(0);
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.socket.moment();
        s.socket.moment(true);
        expect(s.asked(s.made[0])).toEqual([1]);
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

    it("the same turn where no connection can be made: TWO ATTEMPTS FAIL IN IT (the new query's, and the one for the new token), and ONE retry is set, with the pause after a first failure; when it runs and its attempt fails too, the next one is set, with the pause after a third", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.made[1].onopen!({});
        s.then.onEnded = (sub) => sub === 2 && s.socket.subscribe(3, "symbol", "{ q }");
        s.network.down = true;
        s.socket.reconnect("the sign-in was renewed");
        // (The first timer is the probe's, set at the node's close.)
        expect(s.pauses()).toEqual([PROBE, 1000]);
        s.timers[1].run();
        expect(s.pauses()).toEqual([PROBE, 1000, 4000]);
    });

    it("that turn, and whoever is told that the new query ended throws: the throw comes up, and ONE retry is set, with the pause after a first failure; the attempt for the new token was made all the same and failed too, so when the retry runs and its attempt fails, the next one is set with the pause after a third", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.made[1].onopen!({});
        s.then.onEnded = (sub) => {
            if (sub === 2) s.socket.subscribe(3, "symbol", "{ q }");
            if (sub === 3) throw new Error("the plugin's module trapped");
        };
        s.network.down = true;
        expect(() => s.socket.reconnect("the sign-in was renewed")).toThrow("the plugin's module trapped");
        expect(s.pauses()).toEqual([PROBE, 1000]);
        s.timers[1].run();
        expect(s.pauses()).toEqual([PROBE, 1000, 4000]);
    });

    it("after `stop` neither a moment nor a new query makes a connection", () => {
        const s = setup();
        s.turnedAway();
        s.socket.stop();
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.socket.moment(true);
        s.socket.subscribe(2, "symbol", "{ q }");
        s.timers[0].run();
        expect(s.made.length).toBe(1);
    });
});

/** What a subscription ends with when the same service's newer one takes its place. */
const REPLACED = "host: replaced by a newer subscription";

// WHOEVER HOLDS THE SOCKET IS TOLD, WITH THE END OF A SUBSCRIPTION, WHETHER ANY CONNECTION CARRIED ITS QUERY (`ended`,
// its third word). Said only where the subscriptions are ended together: with a connection, with an attempt at one, or
// at the node's reset notice on a probe's connection, where no connection and no attempt ends. One that ends another
// way is never told so, sent or not.
describe("the end of a subscription says whether no connection carried its query", () => {
    const DROPPED = "lost: the connection dropped (1006 )";

    it("one that is listed while a connection is being made, which ends before it opens, is told so; and so is the one asked for again in that turn, when the next attempt ends as the first did", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.then.onEnded = (sub) => sub === 1 && s.socket.subscribe(2, "tokens", "{ q }");
        s.made[0].onclose!({ code: 1006 });
        s.timers[0].run();
        s.made[1].onclose!({ code: 1006 });
        expect([s.ended, s.unsent]).toEqual([[`1 ${DROPPED}`, `2 ${DROPPED}`], [1, 2]]);
    });

    it("one that was sent on a connection and ends with it is not told so", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onclose!({ code: 1006 });
        expect([s.asked(s.made[0]), s.ended, s.unsent]).toEqual([[1], [`1 ${DROPPED}`], []]);
    });

    it("one that another takes the place of is not told so: neither one that was only listed, nor one that was sent", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.socket.subscribe(2, "tokens", "{ other }");
        s.made[0].onopen!({});
        s.socket.subscribe(3, "tokens", "{ q }");
        expect([s.asked(s.made[0]), s.ended, s.unsent]).toEqual([[2, 3], [`1 ${REPLACED}`, `2 ${REPLACED}`], []]);
    });

    it("one that a probe holds back, where the node's reset notice ends it on the probe's connection, is told so: the probe asked no query", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.timers[0].run();
        s.made[1].onopen!({});
        s.say(s.made[1], { type: "reset", block: 5 });
        expect([s.asked(s.made[1]), s.ended, s.unsent]).toEqual([[], [`1 ${NO_PLACE}`, "2 reset: the chain switched forks"], [2]]);
    });

    it("one that a probe held back and that was sent on the probe's connection, once a moment took it over, is not told so when the node closes that connection", () => {
        const s = setup();
        s.turnedAway();
        s.socket.subscribe(2, "tokens", "{ q }");
        s.timers[0].run();
        s.made[1].onopen!({});
        s.clock.now += NO_PLACE_FLOOR_MS;
        s.socket.moment();
        s.made[1].onclose!(FULL);
        expect([s.asked(s.made[1]), s.ended, s.unsent]).toEqual([[2], [`1 ${NO_PLACE}`, `2 ${NO_PLACE}`], []]);
    });
});

describe("a subscription whose sending throws", () => {
    /** A connection that is open and was sent subscription 1, and whose `send` throws from here on. */
    const closing = () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].send = () => {
            throw new Error("the connection is closing");
        };
        return s;
    };

    it("the one whose place it takes is told so all the same, and the throw comes up", () => {
        const s = closing();
        expect(() => s.socket.subscribe(2, "tokens", "{ other }")).toThrow("the connection is closing");
        expect(s.ended).toEqual([`1 ${REPLACED}`]);
    });

    it("the sending's throw is the one that comes up, also where whoever is told of the replaced one throws in its turn", () => {
        const s = closing();
        s.then.onEnded = () => {
            throw new Error("the plugin's module trapped");
        };
        expect(() => s.socket.subscribe(2, "tokens", "{ other }")).toThrow("the connection is closing");
        expect(s.ended).toEqual([`1 ${REPLACED}`]);
    });
});

// WHERE THE SUBSCRIPTIONS ARE ENDED TOGETHER (events.ts `endAll`, and each place that calls it), WHAT WHOEVER IS TOLD
// OF ONE THROWS SKIPS NOTHING: the others are told, the socket does what it does after the ending, and the first
// throw comes up after that. (The state's telling, among what the socket does after the ending, is carried past in
// the same way: the cases after these. Where another step of it throws itself, the holder's answer or the making of
// the next connection, that throw comes up in the first one's place and the rest of those steps is not done: no case
// here has such a step throw.)
describe("whoever is told that a subscription ended throws", () => {
    const TRAP = "the plugin's module trapped";
    const DROPPED = "lost: the connection dropped (1006 )";
    const RESET = "reset: the chain switched forks";
    afterEach(() => void vi.restoreAllMocks());

    /** Two subscriptions, of two services, on a connection the node said is subscribed; whoever is told that the first ended throws. */
    const two = () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.socket.subscribe(2, "symbol", "{ q }");
        s.live(s.made[0]);
        s.then.onEnded = (sub) => {
            if (sub === 1) throw new Error(TRAP);
        };
        return s;
    };

    it("at a lost connection: the second is told, the state is `stale`, and ONE timer is set, with the pause after a first failure; the throw comes up", () => {
        const s = two();
        expect(() => s.made[0].onclose!({ code: 1006 })).toThrow(TRAP);
        expect(s.ended).toEqual([`1 ${DROPPED}`, `2 ${DROPPED}`]);
        expect([s.states.at(-1), s.pauses()]).toEqual([{ status: "stale", reason: DROPPED }, [1000]]);
    });

    it("at the node's close for having no place: the second is told, the state is `not live`, and the one probe is scheduled; the throw comes up", () => {
        const s = two();
        expect(() => s.made[0].onclose!(FULL)).toThrow(TRAP);
        expect([s.ended, s.states.at(-1), s.pauses()]).toEqual([[`1 ${NO_PLACE}`, `2 ${NO_PLACE}`], { status: "not live", reason: NO_PLACE }, [PROBE]]);
    });

    it("at the node's close for the token, where nobody has it asked for again: the second is told, the state is `stale` in the sign-in's words, the holder is told ONCE, and ONE timer is set; the throw comes up", () => {
        const s = two();
        let told = 0;
        s.then.onRefused = () => {
            told += 1;
            return false;
        };
        expect(() => s.made[0].onclose!({ code: CLOSE_TOKEN_ENDED })).toThrow(TRAP);
        expect([s.ended, s.states.at(-1), told, s.pauses()]).toEqual([[`1 ${SIGN_IN_REFUSED}`, `2 ${SIGN_IN_REFUSED}`], { status: "stale", reason: SIGN_IN_REFUSED }, 1, [1000]]);
    });

    it("at the node's close for the token, where the holder has it asked for again: the holder is told ONCE and NO timer is set, and the connection is made when the token is renewed; the throw comes up", () => {
        const s = two();
        let told = 0;
        s.then.onRefused = () => {
            told += 1;
            return true;
        };
        expect(() => s.made[0].onclose!({ code: CLOSE_TOKEN_ENDED })).toThrow(TRAP);
        const after = [told, s.pauses(), s.made.length];
        s.socket.reconnect("the sign-in was renewed");
        expect([after, s.made.length]).toEqual([[1, [], 1], 2]);
    });

    it("at the node's close for what the page may ask: the second is told, and the state is `not live`; the throw comes up", () => {
        // (The number and the node's words go to the console: kept quiet here.)
        vi.spyOn(console, "warn").mockImplementation(() => undefined);
        const s = two();
        expect(() => s.made[0].onclose!({ code: CLOSE_BETWEEN_HOSTS, reason: "another host" })).toThrow(TRAP);
        expect([s.ended, s.states.at(-1)]).toEqual([[`1 ${NO_LIVE_UPDATES}`, `2 ${NO_LIVE_UPDATES}`], { status: "not live", reason: NO_LIVE_UPDATES }]);
    });

    it("at the node's close because the chain goes on from another branch: the second is told, and the connection that follows is made in that turn; the throw comes up", () => {
        const s = two();
        expect(() => s.made[0].onclose!({ code: CLOSE_BRANCH_SWITCHED })).toThrow(TRAP);
        expect([s.ended, s.made.length, s.states.at(-1)]).toEqual([[`1 ${RESET}`, `2 ${RESET}`], 2, { status: "connecting" }]);
    });

    it("where the sign-in is renewed: the second is told, and the connection that says the new token is made in that turn; the throw comes up", () => {
        const s = two();
        expect(() => s.socket.reconnect("the sign-in was renewed")).toThrow(TRAP);
        expect([s.ended, s.made.length, s.states.at(-1)]).toEqual([["1 lost: the sign-in was renewed", "2 lost: the sign-in was renewed"], 2, { status: "connecting" }]);
    });

    it("at the node's reset notice: every later one is told; and where two of those told throw, the first one's throw is the one that comes up", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.socket.subscribe(2, "symbol", "{ q }");
        s.socket.subscribe(3, "nft", "{ q }");
        s.live(s.made[0]);
        s.then.onEnded = (sub) => {
            if (sub < 3) throw new Error(`trap ${sub}`);
        };
        expect(() => s.say(s.made[0], { type: "reset", block: 5 })).toThrow("trap 1");
        expect(s.ended).toEqual([`1 ${RESET}`, `2 ${RESET}`, `3 ${RESET}`]);
    });
});

// WHERE THE SOCKET TELLS ITS STATE AND DOES SOMETHING AFTER IT (events.ts: a drop's retry, the next probe, the asking
// of the token's holder and the token's timer, the making of a connection, the telling of the host's own listeners),
// WHAT WHOEVER IS TOLD THE STATE THROWS SKIPS NONE OF IT: it is done, and the throw comes up after.
describe("whoever is told the socket's state throws", () => {
    const TRAP = "a page's channel threw";

    /** From here on, whoever is told that the state of `s` is `status` throws. */
    const trap = (s: ReturnType<typeof setup>, status: SocketState["status"]) => {
        s.then.onState = (state) => {
            if (state.status === status) throw new Error(TRAP);
        };
    };
    /** A subscription on a connection the node said is subscribed; from there on, whoever is told that the state is `status` throws. */
    const told = (status: SocketState["status"]) => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.live(s.made[0]);
        trap(s, status);
        return s;
    };

    it("at a lost connection: the retry is set all the same, with the pause after a first failure; the throw comes up", () => {
        const s = told("stale");
        expect(() => s.made[0].onclose!({ code: 1006 })).toThrow(TRAP);
        expect(s.pauses()).toEqual([1000]);
    });

    it("at a lost connection, where whoever is told that the subscription ended throws too: the retry is set, and the throw that comes up is the later one, the state's", () => {
        const s = told("stale");
        s.then.onEnded = () => {
            throw new Error("the plugin's module trapped");
        };
        expect(() => s.made[0].onclose!({ code: 1006 })).toThrow(TRAP);
        expect(s.pauses()).toEqual([1000]);
    });

    it("at the node's close for having no place: the one probe is scheduled all the same; the throw comes up", () => {
        const s = told("not live");
        expect(() => s.made[0].onclose!(FULL)).toThrow(TRAP);
        expect(s.pauses()).toEqual([PROBE]);
    });

    it("at the node's close for the token, where nobody has it asked for again: the holder is told ONCE all the same, and ONE timer is set; the throw comes up", () => {
        const s = told("stale");
        let asked = 0;
        s.then.onRefused = () => {
            asked += 1;
            return false;
        };
        expect(() => s.made[0].onclose!({ code: CLOSE_TOKEN_ENDED })).toThrow(TRAP);
        expect([asked, s.pauses()]).toEqual([1, [1000]]);
    });

    it("at the node's close for the token, where the holder renews the sign-in from inside its answer: the holder is asked all the same, AFTER the state was told (`stale` in the sign-in's words, then the `connecting` of the connection its answer makes), and no timer is set; the throw comes up", () => {
        const s = told("stale");
        s.then.onRefused = () => {
            s.socket.reconnect("the sign-in was renewed");
            return true;
        };
        expect(() => s.made[0].onclose!({ code: CLOSE_TOKEN_ENDED })).toThrow(TRAP);
        expect([s.states.slice(-2), s.made.length, s.pauses()]).toEqual([[{ status: "stale", reason: SIGN_IN_REFUSED }, { status: "connecting" }], 2, []]);
    });

    it("at the attempt a drop's retry makes: the connection is made all the same; the throw comes up", () => {
        const s = told("connecting");
        s.made[0].onclose!({ code: 1006 });
        expect(() => s.timers[0].run()).toThrow(TRAP);
        expect(s.made.length).toBe(2);
    });

    it("at the attempt the token's timer makes, where nobody had the token asked for again: the connection is made all the same; the throw comes up", () => {
        const s = told("connecting");
        s.made[0].onclose!({ code: CLOSE_TOKEN_ENDED });
        expect(() => s.timers[0].run()).toThrow(TRAP);
        expect(s.made.length).toBe(2);
    });

    it("at the node's word that the connection is subscribed: the host's own listeners are told the block they are heard from all the same; the throw comes up", () => {
        const s = setup();
        const heard: (number | undefined)[] = [];
        s.socket.register({ service: "files", bits: 1n, kinds: 1, event: () => undefined, heard: (block) => void heard.push(block) });
        s.socket.start();
        s.made[0].onopen!({});
        trap(s, "live");
        expect(() => s.say(s.made[0], { type: "subscribed", block: 7 })).toThrow(TRAP);
        expect(heard).toEqual([7]);
    });
});
