// @vitest-environment node
// THE EVENT SOCKET WHOSE TOKEN THE NODE NO LONGER TAKES. The node closes such
// a socket with a code of its own, 4401: after a `token` message it refuses
// (and then it says no `subscribed` first), and at a query on a socket whose
// token has ended since. Made again by a timer, the socket would say the
// same token and be closed the same way, round and round. So:
//   - nothing is scheduled: the holder is told (`refused`), once, and has
//     the token asked for again; the next connection is `reconnect`'s, when
//     another token is there, or there is none (`stop`: the session is over);
//   - what was subscribed ends in the words of a refused read, and the state
//     told is `stale` with them, never `lost`;
//   - only where the holder says it did NOT ask (it asked a moment ago) the
//     socket falls back to its ordinary pause.
// THE NODE IS STOOD IN FOR HERE: the code is written out as the node sends
// it, never read from the code under test.
import { describe, expect, it } from "vitest";

import { NO_PLACE_FLOOR_MS, type SocketLike, type SocketState, createEventSocket } from "./events";

type Fake = SocketLike & { sent: any[]; closed: boolean };

/** What the node closes a socket with whose token it no longer takes. */
const ENDED = { code: 4401, reason: "invalid_token" };
/** What the host says of a read the node refused for the token (deps.ts). */
const NOT_SIGNED_IN = "not-signed-in: the network no longer takes this sign-in";
const FULL = { code: 1013, reason: "too many subscribers" };

/** `holder`: what whoever holds the socket answers when told of the refusal: it asked for the token (true), it did not (false); "none": nobody is there to tell. */
const setup = (holder: boolean | "none" = true) => {
    const made: Fake[] = [];
    /** The faked clock, and what is scheduled by it. */
    const clock = { now: 1_000_000 };
    const timers: { at: number; ms: number; run: () => void }[] = [];
    const states: SocketState[] = [];
    const ended: string[] = [];
    let token = "first";
    const told = { refused: 0 };
    const asks = holder === "none" ? undefined : holder;
    /** What whoever is told does in the same turn. */
    const then: { onEnded?: (sub: number) => void; onRefused?: () => void } = {};
    /** What the played bytes of a message stand for; bytes that stand for nothing are the node's word that the socket is subscribed. */
    const messages = new WeakMap<object, unknown>();
    const socket = createEventSocket(
        {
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
            setTimeout: (run, ms) => timers.push({ at: clock.now + ms, ms, run }),
            now: () => clock.now,
            random: () => 0.5,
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
            ...(asks === undefined
                ? {}
                : {
                      refused: () => {
                          told.refused += 1;
                          then.onRefused?.();
                          return asks;
                      },
                  }),
        },
    );
    /** THE FAKED CLOCK RUNS `ms` ON: every timer due by then runs, in the order of its time, those set meanwhile too. */
    const pass = (ms: number) => {
        const until = clock.now + ms;
        for (;;) {
            const next = timers.filter((t) => t.at <= until).sort((a, b) => a.at - b.at)[0];
            if (!next) break;
            timers.splice(timers.indexOf(next), 1);
            clock.now = next.at;
            next.run();
        }
        clock.now = until;
    };
    /** A connection that is open and that the node said is subscribed. */
    const live = (fake: Fake) => {
        fake.onopen!({});
        fake.onmessage!({ data: new ArrayBuffer(1) });
    };
    /** One subscription, on a connection the node keeps. */
    const following = () => {
        socket.subscribe(1, "tokens", "{ q }");
        live(made[0]);
    };
    /** The queries asked on `fake`, by their numbers. */
    const asked = (fake: Fake) => fake.sent.map((m) => m.query?.sub).filter(Boolean);
    /** The pauses of everything scheduled and not yet run, in ms. */
    const pauses = () => timers.map((t) => t.ms);
    return { socket, made, pass, pauses, states, ended, told, then, clock, setToken: (t: string) => (token = t), live, following, asked };
};

describe("the event socket the node closed because it no longer takes its token (4401)", () => {
    it("schedules NOTHING and makes no connection: a minute on by the faked clock there is the one socket still", () => {
        const s = setup();
        s.following();
        s.made[0].onclose!(ENDED);
        expect(s.pauses()).toEqual([]);
        s.pass(60_000);
        expect(s.made.length).toBe(1);
    });

    it("the same after a `token` message the node refused: it closes with NO `subscribed` first, so `live` was never said, and nothing is scheduled", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        expect(s.made[0].sent[0].token).toBe("first");
        s.made[0].onclose!(ENDED);
        expect(s.states).toEqual([{ status: "connecting" }, { status: "stale", reason: NOT_SIGNED_IN }]);
        expect(s.told.refused).toBe(1);
        s.pass(60_000);
        expect(s.made.length).toBe(1);
    });

    it("tells the holder ONCE for each such close, and of no other close: not a drop (1006), a reader too slow (1008), a node with no place (1013)", () => {
        const s = setup();
        s.following();
        s.made[0].onclose!(ENDED);
        expect(s.told.refused).toBe(1);
        // (What the closed socket says after is not listened to.)
        s.made[0].onclose!(ENDED);
        expect(s.told.refused).toBe(1);
        // Another token, another connection, the node refuses that one too: told once more.
        s.setToken("second");
        s.socket.reconnect("the sign-in was renewed");
        s.live(s.made[1]);
        s.made[1].onclose!(ENDED);
        expect(s.told.refused).toBe(2);
        for (const close of [{ code: 1006 }, { code: 1008, reason: "too slow" }, FULL, {}]) {
            const other = setup();
            other.following();
            other.made[0].onclose!(close);
            expect(other.told.refused, JSON.stringify(close)).toBe(0);
        }
    });

    it("what was subscribed ends in the words of a refused read, and the state told is `stale` with them: nobody is told `lost`", () => {
        const s = setup();
        s.following();
        s.made[0].onclose!(ENDED);
        expect(s.ended).toEqual([`1 ${NOT_SIGNED_IN}`]);
        expect(s.states.at(-1)).toEqual({ status: "stale", reason: NOT_SIGNED_IN });
        const said = [...s.ended, ...s.states.map((state) => ("reason" in state ? state.reason : ""))];
        expect(said.some((text) => /lost|dropped/.test(text))).toBe(false);
    });

    it("the subscribers are told BEFORE the holder: when it is asked for the token, what was subscribed has ended", () => {
        const s = setup();
        s.following();
        let before: string[] = [];
        s.then.onRefused = () => (before = [...s.ended]);
        s.made[0].onclose!(ENDED);
        expect(before).toEqual([`1 ${NOT_SIGNED_IN}`]);
    });

    it("a token that CHANGED makes the socket again AT ONCE: `reconnect` connects though no connection is open, with no pause, and the new connection says the new token", () => {
        const s = setup();
        s.following();
        s.made[0].onclose!(ENDED);
        s.setToken("second");
        s.socket.reconnect("the sign-in was renewed");
        expect(s.made.length).toBe(2);
        expect(s.pauses()).toEqual([]);
        expect(s.states.at(-1)).toEqual({ status: "connecting" });
        s.live(s.made[1]);
        expect(s.made[1].sent[0].token).toBe("second");
        expect(s.states.at(-1)).toEqual({ status: "live" });
    });

    it("a subscription asked for again IN THE SAME TURN (a plugin may) connects nothing, and goes with the connection the new token makes", () => {
        const s = setup();
        s.following();
        s.then.onEnded = (sub) => sub === 1 && s.socket.subscribe(2, "tokens", "{ q }");
        s.made[0].onclose!(ENDED);
        s.pass(60_000);
        expect(s.made.length).toBe(1);
        s.setToken("second");
        s.socket.reconnect("the sign-in was renewed");
        s.made[1].onopen!({});
        expect(s.asked(s.made[1])).toEqual([2]);
    });

    it("WHERE THE HOLDER DID NOT ASK (it asked a moment ago), the socket falls back to its ordinary pause, which grows: 1 s, then 2 s", () => {
        const s = setup(false);
        s.following();
        s.made[0].onclose!(ENDED);
        expect(s.pauses()).toEqual([1000]);
        s.pass(999);
        expect(s.made.length).toBe(1);
        s.pass(1);
        expect(s.made.length).toBe(2);
        // The node refuses the same token again: told again, and the next pause is the longer one.
        s.made[1].onopen!({});
        s.made[1].onclose!(ENDED);
        expect(s.told.refused).toBe(2);
        expect(s.pauses()).toEqual([2000]);
        // (The pages were told what it is, not that something dropped.)
        expect(s.states.filter((state) => state.status === "stale")).toEqual([
            { status: "stale", reason: NOT_SIGNED_IN },
            { status: "stale", reason: NOT_SIGNED_IN },
        ]);
        // WITH NOBODY TO TELL, the same: the socket is never left with no connection and nothing scheduled.
        const alone = setup("none");
        alone.following();
        alone.made[0].onclose!(ENDED);
        expect(alone.states.at(-1)).toEqual({ status: "stale", reason: NOT_SIGNED_IN });
        expect(alone.pauses()).toEqual([1000]);
        alone.pass(1000);
        expect(alone.made.length).toBe(2);
    });

    it("is read by its NUMBER alone: 4401 with other words, or none, is the token's end; another code with the words `invalid_token` is a drop as ever", () => {
        for (const close of [{ code: 4401, reason: "whatever the node says next year" }, { code: 4401 }]) {
            const s = setup();
            s.following();
            s.made[0].onclose!(close);
            expect(s.told.refused, JSON.stringify(close)).toBe(1);
            expect(s.pauses(), JSON.stringify(close)).toEqual([]);
            expect(s.states.at(-1)).toEqual({ status: "stale", reason: NOT_SIGNED_IN });
        }
        const s = setup();
        s.following();
        s.made[0].onclose!({ code: 1006, reason: "invalid_token" });
        expect(s.told.refused).toBe(0);
        expect(s.pauses()).toEqual([1000]);
        expect(s.states.at(-1)).toEqual({ status: "stale", reason: "lost: the connection dropped (1006 invalid_token)" });
    });

    it("is no failure of the connection: the pause after a real drop that follows is the first one's (1 s)", () => {
        const s = setup();
        s.following();
        s.made[0].onclose!(ENDED);
        s.setToken("second");
        s.socket.reconnect("the sign-in was renewed");
        // (Dropped before the node said anything: nothing has cleared the count of failures meanwhile.)
        s.made[1].onopen!({});
        s.made[1].onclose!({ code: 1006 });
        expect(s.pauses()).toEqual([1000]);
    });

    it("at a node that had NO PLACE the token's end takes that word's place: neither a person's moment nor the probe's timer connects with the refused token", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onclose!(FULL);
        // A person's moment after the floor asks the node again, on a new connection: and the node refuses the token.
        s.socket.subscribe(2, "tokens", "{ q }");
        s.pass(NO_PLACE_FLOOR_MS);
        s.socket.moment();
        expect(s.made.length).toBe(2);
        s.made[1].onopen!({});
        s.made[1].onclose!(ENDED);
        expect(s.states.at(-1)).toEqual({ status: "stale", reason: NOT_SIGNED_IN });
        expect(s.told.refused).toBe(1);
        // A page connects, a window comes to the front, a query nobody asked before is subscribed to; and the probe's time comes.
        s.socket.moment(true);
        s.socket.moment();
        s.socket.subscribe(3, "symbol", "{ other }");
        s.pass(120_000);
        expect(s.made.length).toBe(2);
    });

    it("what the node was asked while it had no place is forgotten with that word: where it has no place AGAIN under the new token, the same query is one it was not asked, and is asked at once", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onclose!(FULL);
        // The same query again, in that time: held. A person's moment after the floor asks it, and the node refuses the token.
        s.socket.subscribe(2, "tokens", "{ q }");
        expect(s.made.length).toBe(1);
        s.pass(NO_PLACE_FLOOR_MS);
        s.socket.moment();
        s.made[1].onopen!({});
        expect(s.asked(s.made[1])).toEqual([2]);
        s.made[1].onclose!(ENDED);
        // Another token; and the node has no place for its connection either. Nothing was asked on it.
        s.setToken("second");
        s.socket.reconnect("the sign-in was renewed");
        s.made[2].onopen!({});
        expect(s.asked(s.made[2])).toEqual([]);
        s.made[2].onclose!(FULL);
        s.socket.subscribe(3, "tokens", "{ q }");
        expect(s.made.length).toBe(4);
    });

    it("a PROBE the node closes for the token is not a probe that came to nothing: the holder is told, and no next probe is scheduled", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onclose!(FULL);
        s.pass(45_000);
        expect(s.made.length).toBe(2);
        s.made[1].onopen!({});
        // (A probe asks no query: it said who it is, and the node refused that.)
        expect(s.asked(s.made[1])).toEqual([]);
        s.made[1].onclose!(ENDED);
        expect(s.told.refused).toBe(1);
        expect(s.states.at(-1)).toEqual({ status: "stale", reason: NOT_SIGNED_IN });
        expect(s.pauses()).toEqual([]);
        s.pass(120_000);
        expect(s.made.length).toBe(2);
    });

    it("once the session is over (`stop`) nothing connects: not a late word that the token was renewed, and not time (nothing was scheduled)", () => {
        const s = setup();
        s.following();
        s.made[0].onclose!(ENDED);
        expect(s.pauses()).toEqual([]);
        s.socket.stop();
        s.setToken("second");
        s.socket.reconnect("the sign-in was renewed");
        s.pass(60_000);
        expect(s.made.length).toBe(1);
    });

    it("a holder that answers by ending the session IN THE SAME TURN is not connected for afterwards", () => {
        const s = setup(false);
        s.following();
        s.then.onRefused = () => s.socket.stop();
        s.made[0].onclose!(ENDED);
        expect(s.pauses()).toEqual([]);
        s.pass(60_000);
        expect(s.made.length).toBe(1);
    });

    it("a holder that CONNECTS in the same turn (another token was there already) and does not say it asked has that ONE connection: no pause is set beside it", () => {
        const s = setup(false);
        s.following();
        s.then.onRefused = () => {
            s.setToken("second");
            s.socket.reconnect("the sign-in was renewed");
        };
        s.made[0].onclose!(ENDED);
        expect(s.made.length).toBe(2);
        expect(s.pauses()).toEqual([]);
        s.pass(60_000);
        expect(s.made.length).toBe(2);
    });
});
