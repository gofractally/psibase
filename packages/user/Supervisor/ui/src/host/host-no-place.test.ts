// @vitest-environment node
// THE HOST AT A NODE THAT HAS NO PLACE FOR ITS EVENT SOCKET (the node answers
// what is asked on the socket and closes it with 1013: events.ts). No timer
// asks such a node its queries again: the one timer makes a bare PROBE,
// which asks nothing until the node keeps it. What does ask, and when, as
// this host sees it:
//   - a page CONNECTS (`attach`): at once, it has nothing to show yet;
//   - a plugin subscribes to anything but what the node was asked since it
//     said so (what it subscribes to again at once, as plugins do, is held;
//     and so is what the host passes on, at a moment of the app, for an app
//     whose query the service refused): at once;
//   - a page CALLS its plugin, or OPENS A LIVE QUERY on it, or its window
//     COMES TO THE FRONT: not within the floor since the node last said so,
//     for that only asks again what the close ended;
//   - a plugin's own call: never.
// And what the pages are told meanwhile: `not live`, once.
// (The socket's own rules, with the played socket alone: events-reconnect.test.ts.)
//
// And WHAT A PAGE IS TOLD OF THE HOST'S FIRST CONNECTION: nothing, until
// something comes of it. The page was told `live` when its plugin started
// (nothing was followed yet, so nothing was behind); the socket's first
// `connecting` is not a `starting` for it, and the node's word that the
// socket is subscribed is not a second `live`. (A follower that asks once
// at each `live` asked twice at every load.)
import { describe, expect, it, vi } from "vitest";

import type { HostCall } from "./broker";
import { NO_PLACE_FLOOR_MS } from "./events";
import { type Channel, ClientHost, type HostDeps, type Payload, toHex } from "./host";
import { memorySubscribed } from "./subscribed";
import { channelOf } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 10));

/** A smallest client plugin (wasm-module.test.ts): memory, alloc, deliver, schema, contract (it says 6), _initialize. */
const smallest = (): Uint8Array => {
    const text = (s: string) => [s.length, ...new TextEncoder().encode(s)];
    const section = (id: number, body: number[]) => [id, body.length, ...body];
    const exported = (name: string, kind: number, index: number) => [...text(name), kind, index];
    const exports = [exported("memory", 2, 0), exported("alloc", 0, 1), exported("deliver", 0, 2), exported("schema", 0, 3), exported("contract", 0, 0), exported("_initialize", 0, 4)];
    return Uint8Array.from([
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        ...section(1, [4, 0x60, 0, 1, 0x7f, 0x60, 1, 0x7f, 1, 0x7f, 0x60, 2, 0x7f, 0x7f, 0, 0x60, 0, 0]),
        ...section(3, [5, 0, 1, 2, 1, 3]),
        ...section(5, [1, 0, 1]),
        ...section(7, [exports.length, ...exports.flat()]),
        ...section(10, [5, ...[4, 0, 0x41, 6, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b]]),
    ]);
};

type Fake = { sent: any[]; closed: boolean; onopen: any; onmessage: any; onclose: any; onerror: any; binaryType: string; send(d: unknown): void; close(): void };

/** What a node at its limit of subscribers closes a socket with, and what the pages are told of it. */
const FULL = { code: 1013, reason: "too many subscribers" };
const NOT_LIVE = "not live: no-place: the node is busy (too many subscribers): what is shown is not live";

const made = () => {
    const connections: Fake[] = [];
    const timers: { run: () => void; ms: number }[] = [];
    /** The host's clock: it moves only where a test moves it. */
    const clock = { now: 5_000_000 };
    /** How often the host asked the node for the chain's id and head (its one request when a lost socket speaks again). */
    const stamps = { asked: 0 };
    /** What the played bytes of a message stand for. */
    const messages = new WeakMap<object, unknown>();
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        session: 1,
        token: () => "the-token",
        subscribed: memorySubscribed([]),
        loadPlugin: async () => new WebAssembly.Module(smallest() as BufferSource),
        headStamp: async () => {
            stamps.asked += 1;
            return 0;
        },
        socket: {
            codec: { pack: (request: unknown) => request, unpack: (data: ArrayBuffer) => messages.get(data), blockEvent: () => undefined },
            accountNumber: () => 1n,
            connect: () => {
                const socket: Fake = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [], closed: false, send: (d) => void socket.sent.push(d), close: () => void (socket.closed = true) };
                connections.push(socket);
                return socket;
            },
        },
        now: () => clock.now,
        setTimeout: (run: () => void, ms: number) => timers.push({ run, ms }),
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    // (No broker in this test: a plugin that started is listed and says nothing; a page's call and its live query are taken and not answered.)
    const nothing = { log: [], outside: [], hostCalls: [], nextDeadline: 0 };
    let requests = 0;
    const taken = () => ({ ...nothing, error: null, request: ++requests });
    const inner = host as unknown as { start(): Promise<void>; broker: unknown; hostCall(call: HostCall): void; answer(): void };
    inner.start = async () => void (inner.broker = { listen: () => undefined, addPlugin: () => nothing, call: taken, live: taken, cancel: () => nothing });
    inner.answer = () => undefined;
    /** A page of `app`, not yet connected: what it is told, as the states' words. */
    const page = (app: string) => {
        const said: Payload[] = [];
        const channel: Channel = channelOf({ app, page: true, send: (payload) => void said.push(payload) });
        const states = () => said.flatMap((p) => (p.kind === "state" ? [`${p.state.status}${p.state.reason ? `: ${p.state.reason}` : ""}`] : []));
        return { channel, states };
    };
    /** The plugin of `app` subscribes to its service, of its own accord (a host call: not a page's). */
    let calls = 0;
    const subscribe = async (app: string, query = "{ q }") => {
        inner.hostCall({
            id: ++calls,
            from: app,
            app,
            origin: app,
            root: 0,
            notification: false,
            method: "subscribe",
            json: JSON.stringify({ request: { content_type: "application/graphql", body: toHex(new TextEncoder().encode(query)) } }),
        } as unknown as HostCall);
        await turns();
    };
    /** The node says `message` on its connection number `n`. */
    const say = (n: number, message: unknown) => {
        const data = new ArrayBuffer(1);
        messages.set(data, message);
        connections[n].onmessage({ data });
    };
    /** The queries asked on connection `n`, by their numbers. */
    const asked = (n: number) => connections[n].sent.map((m) => m.query?.sub).filter(Boolean);
    /**
     * A page of `tokens` is open, its plugin follows its service, and the node has no place: the query is answered
     * and the connection closed with 1013. The plugin subscribes again at once, as plugins do.
     */
    const turnedAway = async () => {
        const wallet = page("tokens");
        host.attach(wallet.channel);
        await turns();
        await subscribe("tokens");
        connections[0].onopen({});
        say(0, { type: "result", sub: 1, block: 7, status: 200, body: new Uint8Array([1]) });
        connections[0].onclose(FULL);
        await subscribe("tokens");
        return wallet;
    };
    return { host, page, subscribe, say, asked, turnedAway, connections, timers, clock, stamps };
};

// (WHO IS SIGNED IN has no part in any of this: the name reaches nothing that is looked at here, and no account is compared.)
describe("the host at a node that has no place for its event socket", () => {
    it("the page is told `not live`, once; the ONE timer set is the probe's (30 to 60 s, spread by chance: a quarter of the way here); and nothing connects as time passes or when the plugin subscribes again (its own call is no moment, and sets no timer)", async () => {
        const h = made();
        const chance = vi.spyOn(Math, "random").mockReturnValue(0.25);
        const wallet = await h.turnedAway().finally(() => chance.mockRestore());
        expect(wallet.states().at(-1)).toBe(NOT_LIVE);
        expect(wallet.states().filter((s) => s === NOT_LIVE)).toEqual([NOT_LIVE]);
        expect(h.timers.map((t) => t.ms)).toEqual([37_500]);
        expect(h.connections.length).toBe(1);
        h.clock.now += 60 * 60_000;
        await h.subscribe("tokens");
        expect(h.connections.length).toBe(1);
        expect(h.timers.length).toBe(1);
    });

    it("THE PROBE: the timer's connection asks NO query and the pages are told nothing; a probe turned away changes nothing; when the node keeps one, what the plugin holds is asked then, the page is told `live`, and the chain's id is asked for, once", async () => {
        const h = made();
        const wallet = await h.turnedAway();
        const before = wallet.states().length;
        h.timers[0].run();
        expect(h.connections.length).toBe(2);
        h.connections[1].onopen({});
        expect(h.connections[1].sent.length).toBe(1);
        expect(h.asked(1)).toEqual([]);
        h.connections[1].onclose(FULL);
        expect(wallet.states().slice(before)).toEqual([]);
        expect(h.timers.length).toBe(2);
        h.timers[1].run();
        h.connections[2].onopen({});
        expect(h.asked(2)).toEqual([]);
        expect(h.stamps.asked).toBe(0);
        h.say(2, { type: "subscribed", block: 12 });
        await turns();
        expect(h.asked(2)).toEqual([2]);
        expect(wallet.states().slice(before)).toEqual(["live"]);
        expect(h.stamps.asked).toBe(1);
    });

    it("A QUERY ITS SERVICE REFUSES, at a node that has no place: the plugin's next subscription is held by the host for a moment of the app (as for any app whose subscription came to nothing), on NO timer. A moment after that wait and INSIDE the floor passes it to the socket and MAKES NO CONNECTION: the node was asked that; it goes with the next connection that asks", async () => {
        const h = made();
        const wallet = h.page("tokens");
        h.host.attach(wallet.channel);
        await turns();
        await h.subscribe("tokens");
        h.connections[0].onopen({});
        // The service's answer is a refusal: the host lets go of the subscription (so the node's close ends none).
        h.say(0, { type: "result", sub: 1, block: 7, status: 400, body: new TextEncoder().encode("no such field") });
        // The plugin subscribes again at once, as plugins do: held by the host, and nothing is scheduled for it.
        await h.subscribe("tokens");
        expect(h.timers).toEqual([]);
        h.connections[0].onclose(FULL);
        // The wait of an app whose subscription failed once (2 s) is over, the floor is not: the page calls.
        h.clock.now += 2000;
        h.host.call(wallet.channel, 1, "balance", "{}");
        expect(h.connections.length).toBe(1);
        h.clock.now += NO_PLACE_FLOOR_MS - 2000;
        h.host.call(wallet.channel, 2, "balance", "{}");
        h.connections[1].onopen({});
        expect(h.asked(1)).toEqual([2]);
    });

    it("INSIDE THE FLOOR a page that connects is served at once: one connection, on which what the plugins hold is asked again", async () => {
        const h = made();
        await h.turnedAway();
        h.clock.now += 1000;
        const shop = h.page("echo");
        h.host.attach(shop.channel);
        expect(h.connections.length).toBe(2);
        h.connections[1].onopen({});
        expect(h.asked(1)).toEqual([2]);
        // Its own plugin's first subscription goes on the same connection.
        await h.subscribe("echo");
        expect(h.asked(1)).toEqual([2, 3]);
    });

    it("INSIDE THE FLOOR a plugin's subscription to a query that the node's close did not end connects at once; its next one to the same, after the close that ended it, does not", async () => {
        const h = made();
        const shop = h.page("echo");
        h.host.attach(shop.channel);
        await h.turnedAway();
        h.clock.now += 1000;
        await h.subscribe("echo");
        expect(h.connections.length).toBe(2);
        h.connections[1].onopen({});
        expect(h.asked(1)).toEqual([2, 3]);
        h.say(1, { type: "result", sub: 3, block: 8, status: 200, body: new Uint8Array([1]) });
        h.connections[1].onclose(FULL);
        await h.subscribe("echo");
        await h.subscribe("tokens");
        expect(h.connections.length).toBe(2);
    });

    it("INSIDE THE FLOOR a page's call, and a live query it opens, make NO connection (they would only ask again what the close ended); the floor over, each makes one", async () => {
        const h = made();
        const wallet = await h.turnedAway();
        h.clock.now += NO_PLACE_FLOOR_MS - 1;
        h.host.call(wallet.channel, 1, "balance", "{}");
        h.host.live(wallet.channel, 1, new Uint8Array([1]));
        await turns();
        expect(h.connections.length).toBe(1);
        // A page's call.
        h.clock.now += 1;
        h.host.call(wallet.channel, 2, "balance", "{}");
        expect(h.connections.length).toBe(2);
        h.connections[1].onopen({});
        expect(h.asked(1)).toEqual([2]);
        h.connections[1].onclose(FULL);
        await h.subscribe("tokens");
        // A live query a page opens. (One it has open already, named again, is not a moment.)
        h.clock.now += NO_PLACE_FLOOR_MS;
        h.host.live(wallet.channel, 1, new Uint8Array([1]));
        expect(h.connections.length).toBe(2);
        h.host.live(wallet.channel, 2, new Uint8Array([1]));
        expect(h.connections.length).toBe(3);
    });

    it("a page's window that COMES TO THE FRONT is a moment under the floor, like a call: none inside it, one after; and a page that is not attached is nobody's moment", async () => {
        const h = made();
        const wallet = await h.turnedAway();
        h.clock.now += NO_PLACE_FLOOR_MS - 1;
        h.host.pageFront(wallet.channel);
        expect(h.connections.length).toBe(1);
        h.clock.now += 1;
        // (A page this host does not have: one that closed, or another host's.)
        h.host.pageFront(h.page("tokens").channel);
        expect(h.connections.length).toBe(1);
        h.host.pageFront(wallet.channel);
        expect(h.connections.length).toBe(2);
    });

    it("a call the host refuses before any plugin hears of it (its byte values are not bytes) is no moment", async () => {
        const h = made();
        const wallet = await h.turnedAway();
        h.clock.now += NO_PLACE_FLOOR_MS;
        h.host.call(wallet.channel, 1, "balance", "{}", { marker: 1 } as never);
        expect(h.connections.length).toBe(1);
    });

    it("at an attempt the pages are told NOTHING (not `starting`), nor `not live` a second time when the node still has no place; when it has one they are told `live`, and the chain's id is asked for then, once", async () => {
        const h = made();
        const wallet = await h.turnedAway();
        const before = wallet.states().length;
        h.clock.now += NO_PLACE_FLOOR_MS;
        h.host.call(wallet.channel, 1, "balance", "{}");
        h.connections[1].onopen({});
        h.say(1, { type: "result", sub: 2, block: 9, status: 200, body: new Uint8Array([1]) });
        h.connections[1].onclose(FULL);
        await h.subscribe("tokens");
        expect(wallet.states().slice(before)).toEqual([]);
        expect(h.stamps.asked).toBe(0);
        h.clock.now += NO_PLACE_FLOOR_MS;
        h.host.call(wallet.channel, 2, "balance", "{}");
        h.connections[2].onopen({});
        h.say(2, { type: "result", sub: 3, block: 12, status: 200, body: new Uint8Array([1]) });
        expect(wallet.states().slice(before)).toEqual([]);
        h.say(2, { type: "subscribed", block: 12 });
        await turns();
        expect(wallet.states().slice(before)).toEqual(["live"]);
        expect(h.stamps.asked).toBe(1);
    });
});

describe("what a page is told of the host's first connection", () => {
    const LOST = "stale: lost: the connection dropped (1006 )".trim();

    it("at a load: `starting`, then `live`, ONCE. The plugin's first subscription makes the socket's first connection, and neither its `connecting` nor the node's word that it is subscribed is told the page again", async () => {
        const h = made();
        const wallet = h.page("tokens");
        h.host.attach(wallet.channel);
        await turns();
        await h.subscribe("tokens");
        h.connections[0].onopen({});
        h.say(0, { type: "subscribed", block: 5 });
        expect(wallet.states()).toEqual(["starting", "live"]);
    });

    it("at a load at a node that has no place: `starting`, `live`, and `not live` when the node closes; no `starting` between", async () => {
        const h = made();
        const wallet = await h.turnedAway();
        expect(wallet.states()).toEqual(["starting", "live", NOT_LIVE]);
    });

    it("a first connection that DROPS is told (`stale`), and the one made after it is a connection made AGAIN: `starting`, then `live`", async () => {
        const h = made();
        const wallet = h.page("tokens");
        h.host.attach(wallet.channel);
        await turns();
        await h.subscribe("tokens");
        h.connections[0].onclose({ code: 1006 });
        expect(wallet.states()).toEqual(["starting", "live", LOST]);
        h.timers[0].run();
        expect(wallet.states()).toEqual(["starting", "live", LOST, "starting"]);
        await h.subscribe("tokens");
        h.connections[1].onopen({});
        h.say(1, { type: "subscribed", block: 5 });
        expect(wallet.states()).toEqual(["starting", "live", LOST, "starting", "live"]);
    });

    it("a state of the same name with ANOTHER reason is a change, and is told: the node closes an attempt for another reason than the last", async () => {
        const h = made();
        const wallet = await h.turnedAway();
        h.clock.now += NO_PLACE_FLOOR_MS;
        h.host.call(wallet.channel, 1, "balance", "{}");
        h.connections[1].onopen({});
        h.connections[1].onclose({ code: 1013, reason: "going down" });
        expect(wallet.states()).toEqual(["starting", "live", NOT_LIVE, "not live: no-place: the node is busy (going down): what is shown is not live"]);
    });

    it("a page that connects WHILE the first connection is under way, its app's plugin running, is told `starting`, `live`: it is not left `starting` for a `live` that is never said", async () => {
        const h = made();
        const wallet = h.page("tokens");
        h.host.attach(wallet.channel);
        await turns();
        await h.subscribe("tokens");
        const second = h.page("tokens");
        h.host.attach(second.channel);
        await turns();
        expect(second.states()).toEqual(["starting", "live"]);
        h.connections[0].onopen({});
        h.say(0, { type: "subscribed", block: 5 });
        expect(second.states()).toEqual(["starting", "live"]);
        // And one that connects while a LATER connection is being made is `starting` until that one is subscribed.
        h.connections[0].onclose({ code: 1006 });
        h.timers[0].run();
        const third = h.page("tokens");
        h.host.attach(third.channel);
        await turns();
        expect(new Set(third.states())).toEqual(new Set(["starting"]));
        h.connections[1].onopen({});
        h.say(1, { type: "subscribed", block: 6 });
        expect(third.states().at(-1)).toBe("live");
    });
});
