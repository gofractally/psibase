// @vitest-environment node
// TWO CLOSES OF THE NODE'S THAT ARE NEITHER A DROP NOR THE TOKEN'S END
// (../socket-closes.ts), on the host's event socket.
//   4403  the node refused a message for what the PAGE that opened the
//         socket may ask. Nothing the socket says next changes that: it
//         RESTS for the rest of the host's life. Nothing is scheduled,
//         nothing wakes it, what it had ends once in one sentence, and a
//         later subscription is kept and not sent.
//   1012  the chain goes on from another branch. Nothing says the token
//         ended: a connection the node had kept is made again at once,
//         with no pause, no token asked for and nobody told that
//         something dropped. One the node never kept takes the pause of a
//         drop, so that a node which closes every connection so is not
//         asked round and round.
// THE NODE IS STOOD IN FOR HERE: each code is written out as the node sends
// it, never read from the code under test.
import { afterEach, describe, expect, it, vi } from "vitest";

import { NO_PLACE_FLOOR_MS, type SocketLike, type SocketState, createEventSocket } from "./events";

type Fake = SocketLike & { sent: any[]; closed: boolean };

/** What the node closes a socket with whose page may not ask what a message named: the code, and the rule's own words. */
const NODE_WORDS = `{"error":"a page may not ask another app's host; use /proxy/<service>/ on its own host"}`;
const REFUSED = { code: 4403, reason: NODE_WORDS };
/** What the node closes a socket with whose token was looked at in a block of a branch that is left. */
const SWITCHED = { code: 1012, reason: "branch switched" };
const FULL = { code: 1013, reason: "too many subscribers" };
/** What the host says, once, where the node does not send this page live updates. */
const NOT_SENT = "host: the network does not send this page live updates: what is shown is not live, and signing in again does not change that";
/** What a subscription ends with when the chain switched forks (the node's reset notice says the same). */
const FORKED = "reset: the chain switched forks";

const setup = () => {
    const made: Fake[] = [];
    /** The faked clock, and what is scheduled by it. */
    const clock = { now: 1_000_000 };
    const timers: { at: number; ms: number; run: () => void }[] = [];
    const states: SocketState[] = [];
    const ended: string[] = [];
    /** Each time the holder was told to drop what it held of a branch: the block named, and what had ended by then. */
    const resets: { block: number; ended: number }[] = [];
    let token = "first";
    const told = { refused: 0 };
    /** What whoever is told does in the same turn. */
    const then: { onEnded?: (sub: number) => void } = {};
    const socket = createEventSocket(
        {
            // (Bytes that stand for nothing are the node's word that the socket is subscribed.)
            codec: { pack: (request: unknown) => request, unpack: () => ({ type: "subscribed", block: 7 }), blockEvent: () => undefined } as never,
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
            reset: (block) => void resets.push({ block, ended: ended.length }),
            refused: () => {
                told.refused += 1;
                return true;
            },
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
    /** Everything a page or a plugin was told in words. */
    const said = () => [...ended, ...states.map((state) => ("reason" in state ? state.reason : ""))];
    return { socket, made, pass, pauses, states, ended, resets, told, then, setToken: (t: string) => (token = t), live, following, asked, said };
};

/** The console is the one place the number and the node's words go: kept quiet here, and read. */
const quiet = () => vi.spyOn(console, "warn").mockImplementation(() => undefined);
afterEach(() => void vi.restoreAllMocks());

describe("the event socket the node closed for what its page may ask (4403)", () => {
    it("schedules NOTHING and is not made again: ten minutes on by the faked clock there is the one socket still", () => {
        quiet();
        const s = setup();
        s.following();
        s.made[0].onclose!(REFUSED);
        expect(s.pauses()).toEqual([]);
        s.pass(600_000);
        expect(s.made.length).toBe(1);
    });

    it("the same at the hello, where the node says no `subscribed` first: `live` was never said, and nothing is scheduled", () => {
        quiet();
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onclose!(REFUSED);
        expect(s.states).toEqual([{ status: "connecting" }, { status: "not live", reason: NOT_SENT }]);
        expect(s.pauses()).toEqual([]);
    });

    it("what it had ends ONCE in the one sentence, and the state told is `not live` with it, once", () => {
        quiet();
        const s = setup();
        s.following();
        s.made[0].onclose!(REFUSED);
        expect(s.ended).toEqual([`1 ${NOT_SENT}`]);
        expect(s.states).toEqual([{ status: "connecting" }, { status: "live" }, { status: "not live", reason: NOT_SENT }]);
    });

    it("no number and none of the node's words reach a page or a plugin, and nobody is told that something dropped", () => {
        quiet();
        const s = setup();
        s.following();
        s.made[0].onclose!(REFUSED);
        expect(s.said().some((text) => /4403|proxy|another app|lost|dropped/.test(text))).toBe(false);
    });

    it("the number and the node's words go to the console, once", () => {
        const warned = quiet();
        const s = setup();
        s.following();
        s.made[0].onclose!(REFUSED);
        expect(warned.mock.calls.map((call) => call.join(" "))).toEqual([expect.stringContaining(`4403 ${NODE_WORDS}`)]);
    });

    it("nobody is asked for a token: signing in again does not change what a page may ask", () => {
        quiet();
        const s = setup();
        s.following();
        s.made[0].onclose!(REFUSED);
        expect(s.told.refused).toBe(0);
    });

    it("the host's own listeners are told that they are not heard", () => {
        quiet();
        const s = setup();
        const heard: (number | undefined)[] = [];
        s.socket.register({ service: "files", bits: 1n, kinds: 1, event: () => undefined, heard: (block) => void heard.push(block) });
        s.following();
        s.made[0].onclose!(REFUSED);
        expect(heard).toEqual([7, undefined]);
    });

    it("NOTHING WAKES IT: not another token (`reconnect`), not a person's moment, not a later subscription, and not time", () => {
        quiet();
        const s = setup();
        s.following();
        s.made[0].onclose!(REFUSED);
        s.setToken("second");
        s.socket.reconnect("the sign-in was renewed");
        s.socket.moment(true);
        s.socket.moment();
        s.socket.subscribe(2, "symbol", "{ other }");
        s.socket.start();
        s.socket.prepare();
        expect(s.pauses()).toEqual([]);
        s.pass(600_000);
        expect(s.made.length).toBe(1);
    });

    it("A LATER SUBSCRIPTION IS KEPT: its call is not ended, and nobody is told the sentence a second time", () => {
        quiet();
        const s = setup();
        s.following();
        s.made[0].onclose!(REFUSED);
        s.socket.subscribe(2, "tokens", "{ q }");
        s.socket.subscribe(3, "symbol", "{ other }");
        expect(s.ended).toEqual([`1 ${NOT_SENT}`]);
        expect(s.states.filter((state) => state.status === "not live")).toEqual([{ status: "not live", reason: NOT_SENT }]);
    });

    it("one asked for again IN THE SAME TURN (a plugin may) is kept the same way: it connects nothing", () => {
        quiet();
        const s = setup();
        s.following();
        s.then.onEnded = (sub) => sub === 1 && s.socket.subscribe(2, "tokens", "{ q }");
        s.made[0].onclose!(REFUSED);
        expect(s.ended).toEqual([`1 ${NOT_SENT}`]);
        s.pass(600_000);
        expect(s.made.length).toBe(1);
    });

    /** A node that had no place, asked again at a person's moment, refuses the page on that connection. */
    const refusedAfterNoPlace = () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onclose!(FULL);
        s.socket.subscribe(2, "tokens", "{ q }");
        s.pass(NO_PLACE_FLOOR_MS);
        s.socket.moment();
        s.made[1].onopen!({});
        s.made[1].onclose!(REFUSED);
        return s;
    };

    it("AT A NODE THAT HAD NO PLACE the refusal takes that word's place: neither a page that connects, nor a moment, nor a query nobody asked before, nor the probe's timer makes a connection", () => {
        quiet();
        const s = refusedAfterNoPlace();
        expect(s.states.at(-1)).toEqual({ status: "not live", reason: NOT_SENT });
        s.socket.moment(true);
        s.socket.moment();
        s.socket.subscribe(3, "symbol", "{ other }");
        s.pass(600_000);
        expect(s.made.length).toBe(2);
    });

    it("and there A LATER SUBSCRIPTION IS NOT SENT: whatever connection there is, opened, is asked nothing of it", () => {
        quiet();
        const s = refusedAfterNoPlace();
        s.socket.subscribe(3, "symbol", "{ other }");
        s.pass(600_000);
        for (const fake of s.made.slice(2)) fake.onopen?.({});
        expect(s.made.flatMap(s.asked)).not.toContain(3);
    });

    it("and there what a plugin asks IN THE SAME TURN as it is told, a query nobody asked before, connects nothing either", () => {
        quiet();
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onclose!(FULL);
        s.socket.subscribe(2, "tokens", "{ q }");
        s.pass(NO_PLACE_FLOOR_MS);
        s.socket.moment();
        s.made[1].onopen!({});
        s.then.onEnded = (sub) => sub === 2 && s.socket.subscribe(3, "symbol", "{ other }");
        s.made[1].onclose!(REFUSED);
        expect(s.ended.at(-1)).toBe(`2 ${NOT_SENT}`);
        expect(s.made.length).toBe(2);
    });

    it("A PROBE closed so is not a probe that came to nothing: no next probe is scheduled, and what was held for its connection ends in the sentence", () => {
        quiet();
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onclose!(FULL);
        // (What a plugin asks again at once is held for the next connection that asks.)
        s.socket.subscribe(2, "tokens", "{ q }");
        // The probe's timer: 30 to 60 s on. (A probe asks no query: what is held is not sent on it.)
        s.pass(60_000);
        s.made[1].onopen!({});
        s.made[1].onclose!(REFUSED);
        expect(s.pauses()).toEqual([]);
        expect(s.ended.at(-1)).toBe(`2 ${NOT_SENT}`);
        expect(s.states.at(-1)).toEqual({ status: "not live", reason: NOT_SENT });
        s.pass(600_000);
        expect(s.made.length).toBe(2);
    });

    it("is read by its NUMBER alone: 4403 with other words, or none, rests; another code with the rule's words is a drop as ever", () => {
        quiet();
        for (const close of [{ code: 4403, reason: "whatever the node says next year" }, { code: 4403 }]) {
            const s = setup();
            s.following();
            s.made[0].onclose!(close);
            expect(s.pauses(), JSON.stringify(close)).toEqual([]);
            expect(s.states.at(-1), JSON.stringify(close)).toEqual({ status: "not live", reason: NOT_SENT });
        }
        const s = setup();
        s.following();
        s.made[0].onclose!({ code: 1006, reason: NODE_WORDS });
        expect(s.states.at(-1)).toEqual({ status: "stale", reason: `lost: the connection dropped (1006 ${NODE_WORDS})` });
    });
});

describe("the event socket the node closed because the chain goes on from another branch (1012)", () => {
    it("A CONNECTION THE NODE HAD KEPT IS MADE AGAIN AT ONCE: the next one is there in the same turn, and nothing is scheduled", () => {
        const s = setup();
        s.following();
        s.made[0].onclose!(SWITCHED);
        expect(s.made.length).toBe(2);
        expect(s.pauses()).toEqual([]);
    });

    it("nobody is told that something dropped: the state is `connecting`, then `live` when the node says so; never `stale`, and no number or word of the close", () => {
        const s = setup();
        s.following();
        s.made[0].onclose!(SWITCHED);
        expect(s.states).toEqual([{ status: "connecting" }, { status: "live" }, { status: "connecting" }]);
        s.live(s.made[1]);
        expect(s.states.at(-1)).toEqual({ status: "live" });
        expect(s.said().some((text) => /1012|branch switched|lost|dropped/.test(text))).toBe(false);
    });

    it("what was subscribed ends as at the node's reset, and the holder is told FIRST, once, to drop what it held of the branch: no block is named (0)", () => {
        const s = setup();
        s.following();
        s.made[0].onclose!(SWITCHED);
        expect(s.ended).toEqual([`1 ${FORKED}`]);
        expect(s.resets).toEqual([{ block: 0, ended: 0 }]);
    });

    it("NO TOKEN IS ASKED OF ANYBODY", () => {
        const s = setup();
        s.following();
        s.made[0].onclose!(SWITCHED);
        expect(s.told.refused).toBe(0);
    });

    it("what a plugin asks again in the same turn goes with the new connection, and with no other", () => {
        const s = setup();
        s.following();
        s.then.onEnded = (sub) => sub === 1 && s.socket.subscribe(2, "tokens", "{ q }");
        s.made[0].onclose!(SWITCHED);
        expect(s.made.length).toBe(2);
        s.made[1].onopen!({});
        expect(s.asked(s.made[1])).toEqual([2]);
    });

    it("the host's own listeners are told that they are not heard meanwhile", () => {
        const s = setup();
        const heard: (number | undefined)[] = [];
        s.socket.register({ service: "files", bits: 1n, kinds: 1, event: () => undefined, heard: (block) => void heard.push(block) });
        s.following();
        s.made[0].onclose!(SWITCHED);
        expect(heard).toEqual([7, undefined]);
    });

    it("is no failure of the connection: the pause after a real drop that follows is the first one's (1 s)", () => {
        const s = setup();
        s.following();
        s.made[0].onclose!(SWITCHED);
        // (Dropped before the node said anything: nothing has cleared the count of failures meanwhile.)
        s.made[1].onopen!({});
        s.made[1].onclose!({ code: 1006 });
        expect(s.pauses()).toEqual([1000]);
    });

    it("ONE THE NODE NEVER KEPT (closed before it said `subscribed`) takes the pause of a drop, which grows: a node that closes every connection so is not asked round and round", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onclose!(SWITCHED);
        expect(s.made.length).toBe(1);
        expect(s.pauses()).toEqual([1000]);
        expect(s.states.at(-1)).toEqual({ status: "stale", reason: "lost: the connection dropped (1012 branch switched)" });
        s.pass(1000);
        s.made[1].onopen!({});
        s.made[1].onclose!(SWITCHED);
        expect(s.pauses()).toEqual([2000]);
    });

    it("is read by its NUMBER alone: 1012 with other words, or none, is made again at once; another code with the words `branch switched` is a drop as ever", () => {
        for (const close of [{ code: 1012, reason: "service restart" }, { code: 1012 }]) {
            const s = setup();
            s.following();
            s.made[0].onclose!(close);
            expect(s.made.length, JSON.stringify(close)).toBe(2);
            expect(s.pauses(), JSON.stringify(close)).toEqual([]);
        }
        const s = setup();
        s.following();
        s.made[0].onclose!({ code: 1006, reason: "branch switched" });
        expect(s.made.length).toBe(1);
    });
});
