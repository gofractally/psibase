// THE HOST'S OWN FILTERS on the event socket (events.ts `own`): asked for with
// the block event, heard whoever else subscribes, and put back when a
// plugin's subscription that took the place of one is over. (The node keeps
// one filter for a service on a socket: services/local/XEvents.)
import { describe, expect, it } from "vitest";

import type { SocketMessage } from "./codec";
import { type SocketLike, createEventSocket } from "./events";

type Fake = SocketLike & { sent: any[]; closed: boolean };
/** A body of this test: whose it is, and (the node's block event) the block it announces. */
type Body = { of: string; head?: number };

const NUMBERS: Record<string, bigint> = { transact: 1n, ipfs: 2n, sites: 3n, tokens: 4n };
const BLOCKS = { service: 1n, mask: 1n << 55n, kinds: 1 };
const FILES = { service: 2n, mask: 2n, kinds: 1 };
const SITES = { service: 3n, mask: 1n, kinds: 1 };

const setup = (own: { service: string; mask: bigint }[] | null = [{ service: "ipfs", mask: 2n }, { service: "sites", mask: 1n }]) => {
    const made: Fake[] = [];
    /** What the host is told, in order. */
    const told: string[] = [];
    const timers: { run: () => void; ms: number }[] = [];
    /** What whoever is told of an ended subscription does in the same turn. */
    const then: { onEnded?: (sub: number) => void } = {};
    const socket = createEventSocket(
        {
            // What is sent is kept as it was asked; what arrives is given as a message (the packing is the codec's own test).
            codec: { pack: (request: unknown) => request, unpack: (data: unknown) => (data as { message: SocketMessage }).message, blockEvent: (body: unknown) => ((body as Body).head === undefined ? undefined : { block: (body as Body).head }) } as never,
            accountNumber: (name) => NUMBERS[name] ?? 0n,
            connect: () => {
                const fake = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [], closed: false, send: (data: unknown) => void fake.sent.push(data), close: () => void (fake.closed = true) } as Fake;
                made.push(fake);
                return fake;
            },
            token: () => "the-token",
            setTimeout: (run, ms) => timers.push({ run, ms }),
            random: () => 0,
            ...(own ? { own } : {}),
        },
        {
            state: () => undefined,
            head: (block) => void told.push(`head ${block}`),
            answer: () => undefined,
            events: (sub, block, bodies) => void told.push(`events ${sub} ${block} ${(bodies as unknown as Body[]).map((b) => b.of).join(",")}`),
            ended: (sub, reason) => {
                told.push(`ended ${sub} ${reason.split(":")[0]}`);
                then.onEnded?.(sub);
            },
            reset: () => void told.push("reset"),
            own: (block, body) => void told.push(`own ${block} ${(body as unknown as Body).of}`),
            hearing: (block) => void told.push(`hearing ${block}`),
        },
    );
    /** The node sends `message` on the connection there is now. */
    const says = (message: object) => {
        const data = new ArrayBuffer(1);
        (data as unknown as { message: object }).message = message;
        made.at(-1)!.onmessage!({ data });
    };
    const events = (sub: number, block: number, ...bodies: Body[]) => says({ type: "events", sub, block, bodies });
    /** The connection is open, and the node has answered its first request. */
    const open = (block = 10) => {
        socket.start();
        made.at(-1)!.onopen!({});
        says({ type: "subscribed", block });
    };
    return { socket, made, told, timers, then, says, events, open, sent: () => made.at(-1)!.sent };
};

describe("the host's own filters on its event socket", () => {
    it("are asked for with each connection's first request, beside the block event; the node's first answer says from which block on they are heard, and no later one does", () => {
        const s = setup();
        s.open(10);
        expect(s.sent()).toEqual([{ token: "the-token", subscribe: [BLOCKS, FILES, SITES] }]);
        expect(s.told).toEqual(["hearing 10"]);
        // (The node answers every later change of what the socket receives the same way: nothing was missed across it.)
        s.socket.subscribe(1, "tokens", "{ q }");
        s.says({ type: "subscribed", block: 14 });
        expect(s.told).toEqual(["hearing 10"]);
    });

    it("WITHOUT any (a guest's host): the block event alone is asked for, nothing is said to be heard, and what comes under the host's number beside the block event is nobody's", () => {
        const s = setup(null);
        s.open(10);
        expect(s.sent()).toEqual([{ token: "the-token", subscribe: [BLOCKS] }]);
        s.events(0, 11, { of: "ipfs" }, { of: "transact", head: 11 });
        expect(s.told).toEqual(["head 11"]);
    });

    it("an event that comes under the host's own number is the host's, with its block; the block event is the head, as ever", () => {
        const s = setup();
        s.open(10);
        s.events(0, 12, { of: "ipfs" }, { of: "transact", head: 11 }, { of: "sites" });
        expect(s.told.slice(1)).toEqual(["own 12 ipfs", "head 11", "own 12 sites"]);
    });

    it("A PLUGIN'S SUBSCRIPTION to a service the host listens to takes the place of the host's filter: its events are the host's too, under the plugin's number; a plugin's subscription to any other service is not looked at", () => {
        const s = setup();
        s.open(10);
        s.socket.subscribe(1, "sites", "{ q }");
        s.socket.subscribe(2, "tokens", "{ q }");
        s.events(1, 12, { of: "sites" });
        s.events(2, 12, { of: "tokens" });
        expect(s.told.slice(1)).toEqual(["own 12 sites", "events 1 12 sites", "events 2 12 tokens"]);
    });

    it("when that subscription is let go, the host's own filter is PUT BACK in its place (the service is not unsubscribed: that would end the host's hearing with it); any other service is unsubscribed, as ever", () => {
        const s = setup();
        s.open(10);
        s.socket.subscribe(1, "sites", "{ q }");
        s.socket.subscribe(2, "tokens", "{ q }");
        const before = s.sent().length;
        s.socket.unsubscribe(1);
        s.socket.unsubscribe(2);
        expect(s.sent().slice(before)).toEqual([{ subscribe: [SITES] }, { unsubscribe: [4n] }]);
        // (Nothing was missed across it: nothing is told.)
        expect(s.told).toEqual(["hearing 10"]);
    });

    it("THE CONNECTION IS LOST: nothing is heard; the next connection asks for the filters again, and its first answer says from which block on", () => {
        const s = setup();
        s.open(10);
        s.made[0].onclose!({ code: 1006, reason: "" });
        expect(s.told).toEqual(["hearing 10", "hearing undefined"]);
        s.timers.at(-1)!.run();
        s.made[1].onopen!({});
        expect(s.made[1].sent).toEqual([{ token: "the-token", subscribe: [BLOCKS, FILES, SITES] }]);
        s.says({ type: "subscribed", block: 20 });
        expect(s.told.slice(2)).toEqual(["hearing 20"]);
    });

    it("THE CONNECTION IS MADE AGAIN for a new token: the same (the old one's filters went with it)", () => {
        const s = setup();
        s.open(10);
        s.socket.reconnect("the sign-in was renewed");
        expect(s.told).toEqual(["hearing 10", "hearing undefined"]);
        s.made[1].onopen!({});
        s.says({ type: "subscribed", block: 20 });
        expect(s.told.slice(2)).toEqual(["hearing 20"]);
    });

    it("THE CHAIN SWITCHED FORKS: heard from the block the node names; the host's filters are put back where a subscription that ends took their place, BEFORE its plugin is told; and a subscription made in the turn it is told is kept", () => {
        const s = setup();
        s.open(10);
        s.socket.subscribe(1, "sites", "{ q }");
        s.socket.subscribe(2, "tokens", "{ q }");
        const before = s.sent().length;
        s.then.onEnded = (sub) => {
            if (sub === 1) s.socket.subscribe(3, "sites", "{ again }");
        };
        s.says({ type: "reset", block: 9 });
        expect(s.told.slice(1)).toEqual(["reset", "hearing 9", "ended 1 reset", "ended 2 reset"]);
        // The host's filter first; then the plugin's new query, which takes its place in turn.
        expect(s.sent().slice(before)).toEqual([{ subscribe: [SITES] }, { query: { sub: 3, service: 3n, target: "/graphql", body: "{ again }" } }]);
        // The new subscription is the socket's: its events are passed on.
        s.events(3, 11, { of: "sites" });
        expect(s.told.slice(5)).toEqual(["own 11 sites", "events 3 11 sites"]);
    });

    it("THE NODE NO LONGER KEEPS THE BLOCKS for a subscription that took the place of one of the host's filters (it sends nothing for it): the filter is put back, and the host's filters count as NOT HEARD for the rest of that connection", () => {
        const s = setup();
        s.open(10);
        s.socket.subscribe(1, "sites", "{ q }");
        const before = s.sent().length;
        s.says({ type: "gap", sub: 1, oldest: 5 });
        expect(s.sent().slice(before)).toEqual([{ subscribe: [SITES] }]);
        expect(s.told.slice(1)).toEqual(["hearing undefined", "ended 1 reset"]);
        // (From which block on it is heard again cannot be told from the answer to an earlier request.)
        s.says({ type: "subscribed", block: 14 });
        s.says({ type: "reset", block: 15 });
        expect(s.told.slice(3)).toEqual(["reset"]);
    });

    it("the same for a subscription to any other service changes nothing of the host's: nothing is sent, nothing is told but its end", () => {
        const s = setup();
        s.open(10);
        s.socket.subscribe(2, "tokens", "{ q }");
        const before = s.sent().length;
        s.says({ type: "gap", sub: 2, oldest: 5 });
        expect(s.sent().length).toBe(before);
        expect(s.told.slice(1)).toEqual(["ended 2 reset"]);
    });
});
