// @vitest-environment node
// THE HOST'S OWN LISTENERS on the event socket (events.ts `register`): what is
// sent for a service is ONE filter, whoever listens to it; an event is handed
// to a listener by its exact type; and a plugin's subscription to such a
// service is that one filter while it lasts.
//
// What stands for the node here keeps a socket's filters AS THE NODE DOES
// (packages/local/XEvents/src/XEvents.cpp): one for a service; a `subscribe`
// or a `query` for a service erases what the socket had for it and adds its
// own; an `unsubscribe` removes it; and an event is sent under the number of
// the filter of its service, if its kind bit and its event bit are both in
// that filter's mask (psibase/UiEvent.hpp `eventMatches`). So a filter that
// was replaced by mistake shows here as it would on a node: the events it
// was for no longer come.
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { accountNumber } from "../sign-in/account-keys";
import { BLOCK_EVENT_BIT, KIND_HISTORY, KIND_UI, type SocketRequest, socketCodec } from "./codec";
import { type Listener, type SocketLike, createEventSocket } from "./events";

const { record, field, list, nested, variant, bytes, fixedBytes, u16, u32, u64, i64 } = psio;

// What the node writes on the event socket (psibase/UiEvent.hpp), packed as it packs it.
const UiEventBody = record("UiEventBody", { service: u64, type: u64, data: field(bytes, { max: 2048 }) });
const Message = variant({
    EventsSubscribed: record("EventsSubscribed", { block: u32 }),
    EventsOfBlock: record("EventsOfBlock", { block: u32, sub: u32, events: list(nested(UiEventBody)), time: u32 }),
    EventsReset: record("EventsReset", { block: u32 }),
    QueryResult: record("QueryResult", { sub: u32, block: u32, status: u16, body: bytes }),
    EventsGap: record("EventsGap", { sub: u32, oldest: u32 }),
});
const BlockEvent = record("BlockEvent", { blockNum: u32, time: i64, producer: u64, commitNum: u32, blockId: fixedBytes(32), previous: fixedBytes(32) });

/** psibase::eventKindShift, eventTypeBits. */
const KIND_SHIFT = 56n;
const TYPE_BITS = (1n << KIND_SHIFT) - 1n;
type Event = { service: bigint; type: bigint; data: Uint8Array };
const KINDS: Record<number, string> = { [KIND_UI]: "ui", [KIND_HISTORY]: "history" };
/** An event of `service`, of one kind and with one event bit. */
const event = (service: string, kind: number, bit: bigint, data: Uint8Array = new Uint8Array(0)): Event => ({ service: accountNumber(service), type: (BigInt(kind) << KIND_SHIFT) | bit, data });
/** The data of the node's block event (psibase/UiEvent.hpp `BlockEvent`) that announces `block`. */
const blockData = (block: number) => BlockEvent.encodeChecked({ blockNum: block, time: 0n, producer: 1n, commitNum: 0, blockId: new Uint8Array(32), previous: new Uint8Array(32) }) as Uint8Array;
/** The node's block event: the transaction service's UI event with the block event's bit. */
const headIs = (block: number) => event("transact", KIND_UI, BLOCK_EVENT_BIT, blockData(block));
/** `transact`'s history event `applied` (psibase/UiEvent.hpp `transactionAppliedBit`). */
const APPLIED_BIT = 2n;
const NAMES = ["transact", "ipfs", "sites", "tokens"];
/** An event as this test tells of it: whose, of which kind, with which bit. */
const told = (body: Uint8Array) => {
    const { service, type } = UiEventBody.decode(body);
    return `${NAMES.find((name) => accountNumber(name) === service)}/${KINDS[Number(type >> KIND_SHIFT)]}/${type & TYPE_BITS}`;
};

const filter = (service: string, mask: bigint, kinds: number) => ({ service: accountNumber(service), mask, kinds });
const BLOCKS = filter("transact", BLOCK_EVENT_BIT, KIND_UI);
const FILES = filter("ipfs", 2n, KIND_UI);
const SITES = filter("sites", 1n, KIND_UI);

/** A socket's filters at the node, and what it sends for them (see the head). */
const nodeOf = (says: (type: string, value: object) => void) => {
    const filters: { service: bigint; mask: bigint; sub: number }[] = [];
    const erase = (service: bigint) => {
        for (let i = filters.length - 1; i >= 0; --i) if (filters[i].service === service) filters.splice(i, 1);
    };
    return {
        /** One request, its members in the order the node applies them. */
        takes: (request: SocketRequest) => {
            for (const service of request.unsubscribe ?? []) erase(service);
            for (const asked of request.subscribe ?? []) {
                erase(asked.service);
                filters.push({ service: asked.service, mask: (BigInt(asked.kinds) << KIND_SHIFT) | (asked.mask & TYPE_BITS), sub: 0 });
            }
            if (request.query) {
                // (A query that names no mask and no kinds: every event of the service, of every kind.)
                erase(request.query.service);
                filters.push({ service: request.query.service, mask: (0xffn << KIND_SHIFT) | TYPE_BITS, sub: request.query.sub });
            }
        },
        /** The events of `block`: each is sent under the number of its service's filter, if that filter matches it. */
        emits: (block: number, ...events: Event[]) => {
            const under = new Map<number, Event[]>();
            for (const each of events) {
                const to = filters.find((f) => f.service === each.service && (each.type & f.mask & ~TYPE_BITS) !== 0n && (each.type & f.mask & TYPE_BITS) !== 0n);
                if (to) under.set(to.sub, [...(under.get(to.sub) ?? []), each]);
            }
            for (const [sub, bodies] of under) says("EventsOfBlock", { block, sub, events: bodies, time: 0 });
        },
    };
};

type Fake = SocketLike & { sent: SocketRequest[]; closed: boolean; node: ReturnType<typeof nodeOf> };

/** A listener of this test: what it is handed and what it is told of being heard goes to `log` under `name`. */
const listener = (log: string[], name: string, service: string, bits: bigint, kinds: number): Listener => ({
    service,
    bits,
    kinds,
    event: (block, body) => void log.push(`${name} ${block} ${told(body)}`),
    heard: (block) => void log.push(`${name} heard ${block}`),
});

/**
 * A host's event socket; `listeners` (by default: of `ipfs`' and of `sites`' changed-site events) are registered before it has a connection.
 * `hearsReset` false: whoever holds the socket gave it nothing to tell of a fork switch.
 */
const setup = (listeners?: (log: string[]) => Listener[], hearsReset = true) => {
    const made: Fake[] = [];
    /** What the host and its listeners are told, in order. */
    const log: string[] = [];
    const timers: { run: () => void; ms: number }[] = [];
    /** Each state the socket told, in order. */
    const states: string[] = [];
    /** What whoever is told of an ended subscription does in the same turn. */
    const then: { onEnded?: (sub: number) => void } = {};
    /** The node sends one message on the connection there is now. */
    const says = (type: string, value: object) => {
        const packed = Message.encodeChecked({ type, value } as never) as Uint8Array;
        made.at(-1)!.onmessage!({ data: packed.buffer.slice(packed.byteOffset, packed.byteOffset + packed.byteLength) });
    };
    const socket = createEventSocket(
        {
            // (What is sent is kept as it was asked, taken by the node, and packed as ever.)
            codec: { ...socketCodec, pack: (asked: SocketRequest) => (made.at(-1)!.sent.push(asked), made.at(-1)!.node.takes(asked), socketCodec.pack(asked)) },
            accountNumber,
            connect: () => {
                const fake = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [], closed: false, node: nodeOf(says), send: () => undefined, close: () => void (fake.closed = true) } as Fake;
                made.push(fake);
                return fake;
            },
            token: () => "the-token",
            setTimeout: (run, ms) => timers.push({ run, ms }),
            // (The floor under a person's moments at a node with no place is read by it: events-reconnect.test.ts.)
            now: () => 1_000_000,
            random: () => 0,
        },
        {
            state: (state) => void states.push(state.status),
            head: (block) => void log.push(`head ${block}`),
            answer: () => undefined,
            events: (sub, block, _time, bodies) => void log.push(`plugin ${sub} ${block} ${bodies.map(told).join(",")}`),
            ended: (sub, reason) => {
                log.push(`ended ${sub} ${reason.split(":")[0]}`);
                then.onEnded?.(sub);
            },
            ...(hearsReset ? { reset: (block: number) => void log.push(`reset ${block}`) } : {}),
        },
    );
    for (const each of (listeners ?? ((to) => [listener(to, "files", "ipfs", 2n, KIND_UI), listener(to, "sites", "sites", 1n, KIND_UI)]))(log)) socket.register(each);
    /** The connection is open, and the node has answered its first request. */
    const open = (block = 10) => {
        socket.start();
        made.at(-1)!.onopen!({});
        says("EventsSubscribed", { block });
    };
    /** What the host and its listeners were told since this was last asked. */
    let read = 0;
    const next = () => {
        const since = log.slice(read);
        read = log.length;
        return since;
    };
    return { socket, made, log, states, next, timers, then, says, open, sent: () => made.at(-1)!.sent, emits: (block: number, ...events: Event[]) => made.at(-1)!.node.emits(block, ...events) };
};

/** A listener of `transact`'s history event `applied`: a second listener of the service the block event is of. */
const applied = (log: string[]) => listener(log, "applied", "transact", APPLIED_BIT, KIND_HISTORY);
const BLOCKS_AND_APPLIED = filter("transact", BLOCK_EVENT_BIT | APPLIED_BIT, KIND_UI | KIND_HISTORY);

describe("what is sent for a service is ONE filter (the node keeps one for a service on a socket)", () => {
    it("the listeners registered before the connection go with its first request, one filter for each service; the node's first answer says from which block on each is heard, and no later one does", () => {
        const s = setup();
        s.open(10);
        expect(s.sent()).toEqual([{ token: "the-token", subscribe: [BLOCKS, FILES, SITES] }]);
        expect(s.next()).toEqual(["files heard 10", "sites heard 10"]);
        // (The node answers every later change of what the socket receives the same way: nothing was missed across it.)
        s.socket.subscribe(1, "tokens", "{ q }");
        s.says("EventsSubscribed", { block: 14 });
        expect(s.next()).toEqual([]);
    });

    it("WITHOUT any (a guest's host): the block event alone is asked for, and what comes under the host's number beside it is nobody's", () => {
        const s = setup(() => []);
        s.open(10);
        expect(s.sent()).toEqual([{ token: "the-token", subscribe: [BLOCKS] }]);
        // (As a node that sent it all the same.)
        s.says("EventsOfBlock", { block: 11, sub: 0, time: 0, events: [event("ipfs", KIND_UI, 2n), headIs(11)] });
        expect(s.next()).toEqual(["head 11"]);
    });

    it("TWO LISTENERS OF ONE SERVICE (the block event's reader, and one of `transact`'s history event): ONE filter with the bits and the kinds of both, and each gets its events", () => {
        const s = setup((log) => [applied(log)]);
        s.open(10);
        expect(s.sent()).toEqual([{ token: "the-token", subscribe: [BLOCKS_AND_APPLIED] }]);
        s.emits(11, event("transact", KIND_HISTORY, APPLIED_BIT), headIs(11));
        expect(s.next()).toEqual(["applied heard 10", "applied 11 transact/history/2", "head 11"]);
    });

    it("A LISTENER REGISTERED ON AN OPEN CONNECTION: its service's one filter is sent again with its bits and kinds in it, so the listeners there were go on getting theirs (the block event still arrives); it is told a block with the next connection", () => {
        const s = setup();
        s.open(10);
        s.next();
        // (A plugin's subscription to another service is no reason to send nothing.)
        s.socket.subscribe(5, "tokens", "{ q }");
        s.socket.register(applied(s.log));
        expect(s.sent().slice(2)).toEqual([{ subscribe: [BLOCKS_AND_APPLIED] }]);
        // (The node answers that change too: it is no answer to a connection's first request, and tells nobody a block.)
        s.says("EventsSubscribed", { block: 12 });
        s.emits(13, event("transact", KIND_HISTORY, APPLIED_BIT), headIs(13), event("ipfs", KIND_UI, 2n));
        expect(s.next()).toEqual(["applied 13 transact/history/2", "head 13", "files 13 ipfs/ui/2"]);
        s.made[0].onclose!({ code: 1006, reason: "" });
        s.timers.at(-1)!.run();
        s.made[1].onopen!({});
        expect(s.made[1].sent).toEqual([{ token: "the-token", subscribe: [BLOCKS_AND_APPLIED, FILES, SITES] }]);
        s.says("EventsSubscribed", { block: 20 });
        expect(s.next()).toEqual(["files heard undefined", "sites heard undefined", "ended 5 lost", "files heard 20", "sites heard 20", "applied heard 20"]);
    });
});

describe("an event is handed to a listener by its exact type", () => {
    it("the one filter of two listeners matches an event of one's kind with the other's bit: NEITHER is handed it, and neither is handed the other's", () => {
        const s = setup((log) => [applied(log)]);
        s.open(10);
        s.next();
        // A history event with the block event's bit (its data says a head, to whoever would read it as one), and a UI event with `applied`'s bit.
        s.emits(11, event("transact", KIND_HISTORY, BLOCK_EVENT_BIT, blockData(99)), event("transact", KIND_UI, APPLIED_BIT));
        expect(s.next()).toEqual([]);
        s.emits(12, headIs(12), event("transact", KIND_HISTORY, APPLIED_BIT));
        expect(s.next()).toEqual(["head 12", "applied 12 transact/history/2"]);
    });

    it("another event of the same kind, another kind with the same bit, and another service's event with the same type are not a listener's", () => {
        const s = setup();
        s.open(10);
        s.next();
        // (As a node that sent them all under the host's number.)
        s.says("EventsOfBlock", { block: 11, sub: 0, time: 0, events: [event("ipfs", KIND_UI, 1n), event("ipfs", KIND_HISTORY, 2n), event("tokens", KIND_UI, 2n), event("sites", KIND_UI, 2n), event("ipfs", KIND_UI, 2n), event("sites", KIND_UI, 1n)] });
        expect(s.next()).toEqual(["files 11 ipfs/ui/2", "sites 11 sites/ui/1"]);
    });
});

describe("a plugin's subscription to a service that has a listener", () => {
    it("IS THAT SERVICE'S ONE FILTER while it lasts (a query: every event of the service): the plugin is sent them all under its number, and the listener still gets its own from there, and no other; a subscription to any other service is the plugin's alone", () => {
        const s = setup();
        s.open(10);
        s.next();
        s.socket.subscribe(1, "ipfs", "{ q }");
        s.socket.subscribe(2, "tokens", "{ q }");
        s.emits(12, event("ipfs", KIND_UI, 1n), event("ipfs", KIND_UI, 2n), event("ipfs", KIND_HISTORY, 2n), event("tokens", KIND_UI, 2n), event("sites", KIND_UI, 1n), headIs(12));
        expect(s.next()).toEqual(["files 12 ipfs/ui/2", "plugin 1 12 ipfs/ui/1,ipfs/ui/2,ipfs/history/2", "plugin 2 12 tokens/ui/2", "sites 12 sites/ui/1", "head 12"]);
    });

    it("when it is let go, the service's one filter is PUT BACK in its place (the service is not unsubscribed: that would end its listeners with it), and the listener goes on getting its events; any other service is unsubscribed, as ever", () => {
        const s = setup();
        s.open(10);
        s.next();
        s.socket.subscribe(1, "sites", "{ q }");
        s.socket.subscribe(2, "tokens", "{ q }");
        const before = s.sent().length;
        s.socket.unsubscribe(1);
        s.socket.unsubscribe(2);
        expect(s.sent().slice(before)).toEqual([{ subscribe: [SITES] }, { unsubscribe: [accountNumber("tokens")] }]);
        s.emits(13, event("sites", KIND_UI, 1n), event("sites", KIND_UI, 2n), event("tokens", KIND_UI, 2n));
        // (Nothing was missed across it: nobody is told a block.)
        expect(s.next()).toEqual(["sites 13 sites/ui/1"]);
    });

    it("EVENTS STILL ON THEIR WAY under the number of a subscription that was let go are the listeners' all the same (the node does not send them again under another number), and no longer the plugin's", () => {
        const s = setup();
        s.open(10);
        s.next();
        s.socket.subscribe(1, "sites", "{ q }");
        s.socket.unsubscribe(1);
        // (As a node that sent block 12's before it took the request that ended the subscription.)
        s.says("EventsOfBlock", { block: 12, sub: 1, time: 0, events: [event("sites", KIND_UI, 1n), event("sites", KIND_UI, 2n)] });
        expect(s.next()).toEqual(["sites 12 sites/ui/1"]);
    });

    it("to `transact` itself: the block event is read from under the plugin's number, and comes under the host's again when the subscription is let go", () => {
        const s = setup();
        s.open(10);
        s.next();
        s.socket.subscribe(1, "transact", "{ q }");
        s.emits(11, headIs(11));
        expect(s.next()).toEqual(["head 11", "plugin 1 11 transact/ui/36028797018963968"]);
        s.socket.unsubscribe(1);
        expect(s.sent().at(-1)).toEqual({ subscribe: [BLOCKS] });
        s.emits(12, headIs(12));
        expect(s.next()).toEqual(["head 12"]);
    });

    it("A LISTENER REGISTERED WHILE IT LASTS: nothing is sent (the plugin's filter is every event of the service, and stays the plugin's), the listener gets its own from under the plugin's number, and its filter is sent when the subscription is let go", () => {
        const s = setup(() => []);
        s.open(10);
        s.socket.subscribe(1, "ipfs", "{ q }");
        const before = s.sent().length;
        s.socket.register(listener(s.log, "files", "ipfs", 2n, KIND_UI));
        expect(s.sent().length).toBe(before);
        s.emits(12, event("ipfs", KIND_UI, 1n), event("ipfs", KIND_UI, 2n));
        expect(s.next()).toEqual(["files 12 ipfs/ui/2", "plugin 1 12 ipfs/ui/1,ipfs/ui/2"]);
        s.socket.unsubscribe(1);
        expect(s.sent().slice(before)).toEqual([{ subscribe: [FILES] }]);
        s.emits(13, event("ipfs", KIND_UI, 1n), event("ipfs", KIND_UI, 2n));
        expect(s.next()).toEqual(["files 13 ipfs/ui/2"]);
    });
});

describe("at a node that has no place (1013), the listeners and the probe (events.ts, both halves of the top)", () => {
    it("A PROBE'S ONE REQUEST IS THE LISTENERS' FILTERS, one for each service, AND NO QUERY IS SENT ON A PROBE: not at its opening though one is held, and not when what the close ended is subscribed to again while it is open; one that comes to nothing tells no listener anything; and when the node says a probe is subscribed, each listener is heard from that block and what is subscribed to is asked then", () => {
        const s = setup();
        s.open(10);
        s.socket.subscribe(1, "tokens", "{ q }");
        expect(s.next()).toEqual(["files heard 10", "sites heard 10"]);
        expect(s.states).toEqual(["connecting", "live"]);
        // The node has no place: the listeners are not heard, and the subscription ends.
        s.made[0].onclose!({ code: 1013, reason: "full" });
        expect(s.next()).toEqual(["files heard undefined", "sites heard undefined", "ended 1 no-place"]);
        // (Its plugin asks the same again at once: held, and no connection is made for it.)
        s.socket.subscribe(2, "tokens", "{ q }");
        expect(s.made.length).toBe(1);
        // THE PROBE, 30 s on: who this is and the listeners' filters, the block's among them. Nothing else.
        const bare = [{ token: "the-token", subscribe: [BLOCKS, FILES, SITES] }];
        expect(s.timers.at(-1)!.ms).toBe(30_000);
        s.timers.at(-1)!.run();
        s.made[1].onopen!({});
        expect(s.made[1].sent).toEqual(bare);
        // (Asked the same once more while the probe is open: held still, and the probe stays bare.)
        s.socket.subscribe(3, "tokens", "{ q }");
        expect(s.made[1].sent).toEqual(bare);
        expect(s.next()).toEqual(["ended 2 host"]);
        // The node has no place for it either: nobody is told anything, and the next one is scheduled.
        const timers = s.timers.length;
        s.made[1].onclose!({ code: 1013, reason: "full" });
        expect(s.next()).toEqual([]);
        expect(s.timers.length).toBe(timers + 1);
        // THE NEXT PROBE IS KEPT. Open and not yet subscribed, it has sent the same one request, nobody was told
        // anything, and the state is as the close left it.
        s.timers.at(-1)!.run();
        s.made[2].onopen!({});
        expect(s.made[2].sent).toEqual(bare);
        expect(s.next()).toEqual([]);
        expect(s.states).toEqual(["connecting", "live", "not live"]);
        // The node's word is the answer to that request: each listener is heard from its block, the state is live,
        // and only now is the query asked.
        s.says("EventsSubscribed", { block: 30 });
        expect(s.next()).toEqual(["files heard 30", "sites heard 30"]);
        expect(s.states).toEqual(["connecting", "live", "not live", "live"]);
        expect(s.made[2].sent.slice(1).map((asked) => asked.query?.sub)).toEqual([3]);
        // (And their events come: under the node's number, as on any connection.)
        s.emits(31, event("ipfs", KIND_UI, 2n), headIs(31));
        expect(s.next()).toEqual(["files 31 ipfs/ui/2", "head 31"]);
    });

    it("A LISTENER REGISTERED WHILE A PROBE IS OPEN has its service's one filter sent on it, and no query goes with it; it is told a block with the next connection, like one registered on any open connection", () => {
        const s = setup();
        s.open(10);
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onclose!({ code: 1013, reason: "full" });
        s.socket.subscribe(2, "tokens", "{ q }");
        s.next();
        s.timers.at(-1)!.run();
        s.made[1].onopen!({});
        s.socket.register(applied(s.log));
        expect(s.made[1].sent).toEqual([{ token: "the-token", subscribe: [BLOCKS, FILES, SITES] }, { subscribe: [BLOCKS_AND_APPLIED] }]);
        // (Nobody was told anything by that, and the state is not live.)
        expect(s.next()).toEqual([]);
        expect(s.states.at(-1)).toBe("not live");
        // The node keeps the probe: those of its first request are heard, the query is asked, and the state is live.
        s.says("EventsSubscribed", { block: 30 });
        expect(s.next()).toEqual(["files heard 30", "sites heard 30"]);
        expect(s.states.at(-1)).toBe("live");
        expect(s.made[1].sent.slice(2).map((asked) => asked.query?.sub)).toEqual([2]);
        // (Its answer to the listener's filter tells nobody a block; the listener's events come all the same.)
        s.says("EventsSubscribed", { block: 30 });
        s.emits(31, event("transact", KIND_HISTORY, APPLIED_BIT), headIs(31));
        expect(s.next()).toEqual(["applied 31 transact/history/2", "head 31"]);
    });

    it("NOTHING IS SAID BEFORE THE NODE'S WORD THAT THE CONNECTION IS SUBSCRIBED: not when it opens, and not when a query asked on it is answered (a node with no place answers, and then closes). The state is not `live` and no listener is told a block; and at that close no listener is told it is not heard, for none was", () => {
        const s = setup();
        s.socket.subscribe(1, "tokens", "{ q }");
        s.made[0].onopen!({});
        // (No probe: the listeners' filters, and then the query.)
        expect(s.sent().map((asked) => Object.keys(asked))).toEqual([["token", "subscribe"], ["query"]]);
        expect(s.next()).toEqual([]);
        expect(s.states).toEqual(["connecting"]);
        s.says("QueryResult", { sub: 1, block: 9, status: 200, body: new Uint8Array(0) });
        expect(s.next()).toEqual([]);
        expect(s.states).toEqual(["connecting"]);
        s.made[0].onclose!({ code: 1013, reason: "full" });
        expect(s.next()).toEqual(["ended 1 no-place"]);
        expect(s.states).toEqual(["connecting", "not live"]);
    });
});

describe("whether a listener is heard", () => {
    it("THE CONNECTION IS LOST: nothing is heard; the next connection asks for the filters again, and its first answer says from which block on", () => {
        const s = setup();
        s.open(10);
        s.made[0].onclose!({ code: 1006, reason: "" });
        expect(s.next()).toEqual(["files heard 10", "sites heard 10", "files heard undefined", "sites heard undefined"]);
        s.timers.at(-1)!.run();
        s.made[1].onopen!({});
        expect(s.made[1].sent).toEqual([{ token: "the-token", subscribe: [BLOCKS, FILES, SITES] }]);
        s.says("EventsSubscribed", { block: 20 });
        expect(s.next()).toEqual(["files heard 20", "sites heard 20"]);
    });

    it("THE CONNECTION IS MADE AGAIN for a new token: the same (the old one's filters went with it)", () => {
        const s = setup();
        s.open(10);
        s.next();
        s.socket.reconnect("the sign-in was renewed");
        expect(s.next()).toEqual(["files heard undefined", "sites heard undefined"]);
        s.made[1].onopen!({});
        s.says("EventsSubscribed", { block: 20 });
        expect(s.next()).toEqual(["files heard 20", "sites heard 20"]);
    });

    it("THE CHAIN SWITCHED FORKS: heard from the block the node names; a service's filter is put back where a subscription that ends took its place, BEFORE its plugin is told; and a subscription made in the turn it is told is kept", () => {
        const s = setup();
        s.open(10);
        s.next();
        s.socket.subscribe(1, "sites", "{ q }");
        s.socket.subscribe(2, "tokens", "{ q }");
        const before = s.sent().length;
        s.then.onEnded = (sub) => {
            if (sub === 1) s.socket.subscribe(3, "sites", "{ again }");
        };
        s.says("EventsReset", { block: 9 });
        // (Whoever holds the socket is told first, WITH THE BLOCK THE NODE NAMES.)
        expect(s.next()).toEqual(["reset 9", "files heard 9", "sites heard 9", "ended 1 reset", "ended 2 reset"]);
        // The listeners' filter first; then the plugin's new query, which takes its place in turn.
        expect(s.sent().slice(before)).toEqual([{ subscribe: [SITES] }, { query: { sub: 3, service: accountNumber("sites"), target: "/graphql", body: "{ again }" } }]);
        // The new subscription is the socket's: its events are passed on, and the listener's are handed out from under it.
        s.emits(11, event("sites", KIND_UI, 1n));
        expect(s.next()).toEqual(["sites 11 sites/ui/1", "plugin 3 11 sites/ui/1"]);
    });

    it("THE NODE NO LONGER KEEPS THE BLOCKS for a subscription that took the place of a service's filter (it sends nothing for it): the filter is put back, and the listeners OF THAT SERVICE count as not heard for the rest of that connection; another service's are heard as before", () => {
        const s = setup();
        s.open(10);
        s.next();
        s.socket.subscribe(1, "sites", "{ q }");
        const before = s.sent().length;
        s.says("EventsGap", { sub: 1, oldest: 5 });
        expect(s.sent().slice(before)).toEqual([{ subscribe: [SITES] }]);
        expect(s.next()).toEqual(["sites heard undefined", "ended 1 reset"]);
        // (From which block on it is heard again cannot be told from the answer to an earlier request.)
        s.says("EventsSubscribed", { block: 14 });
        s.says("EventsReset", { block: 15 });
        expect(s.next()).toEqual(["reset 15", "files heard 15"]);
    });

    it("THE CHAIN SWITCHED FORKS, and whoever holds the socket gave it nothing to tell of that: nothing is thrown, and the rest happens as ever", () => {
        const s = setup(undefined, false);
        s.open(10);
        s.next();
        s.socket.subscribe(1, "sites", "{ q }");
        expect(() => s.says("EventsReset", { block: 9 })).not.toThrow();
        expect(s.next()).toEqual(["files heard 9", "sites heard 9", "ended 1 reset"]);
    });

    it("the same for a subscription to a service nobody here listens to changes nothing of the listeners': nothing is sent, nothing is told but its end", () => {
        const s = setup();
        s.open(10);
        s.next();
        s.socket.subscribe(2, "tokens", "{ q }");
        const before = s.sent().length;
        s.says("EventsGap", { sub: 2, oldest: 5 });
        expect(s.sent().length).toBe(before);
        expect(s.next()).toEqual(["ended 2 reset"]);
    });
});
