// A message the node sends that cannot be read is not dropped in silence
// (gofractally/psibase#2659: the node and the Supervisor change together;
// a node of another release sends a block's events in a form this
// Supervisor does not read). With it dropped the state stayed "live" and
// every view kept its first answer for good, with nothing to say why.
import { describe, expect, it } from "vitest";

import { socketCodec } from "./codec";
import { type SocketLike, type SocketState, createEventSocket } from "./events";

type Fake = SocketLike & { sent: Uint8Array[]; closed: boolean };

const fromHex = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (byte) => parseInt(byte, 16)).buffer as ArrayBuffer;
// EventsSubscribed(7); the events of block 5 for subscription 6, none, as
// a node wrote them before the block's time was a member.
const SUBSCRIBED = "000407000000";
const EVENTS_BEFORE_2659 = "010c00000005000000060000000c000000";

const setup = () => {
    const made: Fake[] = [];
    const timers: { run: () => void; ms: number }[] = [];
    const states: SocketState[] = [];
    const ended: string[] = [];
    /** What whoever is told of an ended subscription does in the same turn. */
    const then: { onEnded?: () => void } = {};
    const socket = createEventSocket(
        {
            // The codec itself: what cannot be read is what IT cannot read.
            codec: socketCodec,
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
                    send: (data: Uint8Array) => void fake.sent.push(data),
                    close: () => void (fake.closed = true),
                };
                made.push(fake);
                return fake;
            },
            token: () => "token",
            setTimeout: (run, ms) => timers.push({ run, ms }),
            now: () => 0,
            random: () => 0,
        },
        {
            state: (s) => states.push(s),
            head: () => undefined,
            answer: () => undefined,
            events: () => undefined,
            ended: (sub, reason) => {
                ended.push(`${sub} ${reason}`);
                then.onEnded?.();
            },
        },
    );
    return { socket, made, timers, states, ended, then };
};

describe("a message from the node that cannot be read", () => {
    it("ends the live state with a reason a person can read: every subscription ends with it, the connection is closed, and the node is asked again much later", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onmessage!({ data: fromHex(SUBSCRIBED) });
        expect(s.states).toEqual([{ status: "connecting" }, { status: "live" }]);

        s.made[0].onmessage!({ data: fromHex(EVENTS_BEFORE_2659) });
        expect(s.states).toHaveLength(3);
        const state = s.states[2];
        expect(state.status).toBe("not live");
        const reason = (state as { reason: string }).reason;
        expect(reason).toMatch(/^host: the node sent a message this page's software cannot read \(.+\): they are different versions\. Reload the page; if this stays, the node needs updating\. What is shown is not live\.$/);
        expect(s.ended).toEqual([`1 ${reason}`]);
        expect(s.made[0].closed).toBe(true);
        // One timer, for the next connection: half a minute at the least, not at once.
        expect(s.timers.map((t) => t.ms)).toEqual([30_000]);
        expect(s.made).toHaveLength(1);
        // What the closed connection says after that is nobody's.
        s.made[0].onclose!({ code: 1006 });
        s.made[0].onmessage!({ data: fromHex(SUBSCRIBED) });
        expect(s.states).toHaveLength(3);
        expect(s.timers).toHaveLength(1);
    });

    it("is the first thing the connection said: the state was never live, and is `not live` with the reason", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onmessage!({ data: fromHex(EVENTS_BEFORE_2659) });
        expect(s.states.map((state) => state.status)).toEqual(["connecting", "not live"]);
    });

    it("whoever is told that its subscription ended throws: the connection is closed all the same, the state is `not live`, the one timer is set, and the throw comes up", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onmessage!({ data: fromHex(SUBSCRIBED) });
        s.then.onEnded = () => {
            throw new Error("the plugin's module trapped");
        };
        expect(() => s.made[0].onmessage!({ data: fromHex(EVENTS_BEFORE_2659) })).toThrow("the plugin's module trapped");
        expect(s.made[0].closed).toBe(true);
        expect([s.states.at(-1)?.status, s.timers.map((t) => t.ms)]).toEqual(["not live", [30_000]]);
    });
});
