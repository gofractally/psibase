// @vitest-environment node
// THE BLOCK'S TIME reaches a plugin (psibase_client_plugin `Update.time`):
// the node says it in the block's own event, the last of its block; the
// host passes it on with that block's notice and with nothing else. Who is
// told of which block, and when, is as it was (`tellsOf`).
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import type { HostCall } from "./broker";
import { BLOCK_EVENT_BIT, socketCodec } from "./codec";
import { type SocketLike, createEventSocket } from "./events";
import { ClientHost, type HostDeps, toHex } from "./host";
import { memorySubscribed } from "./subscribed";
import { memoryVouches } from "./vouches";

const TRANSACT = 77n;
const TIME = 1_797_093_541_500_000; // microseconds since 1970
const UiEventBody = psio.record("UiEventBody", { service: psio.u64, type: psio.u64, data: psio.field(psio.bytes, { max: 2048 }) });
const BlockEvent = psio.record("BlockEvent", {
    blockNum: psio.u32,
    time: psio.i64,
    producer: psio.u64,
    commitNum: psio.u32,
    blockId: psio.fixedBytes(32),
    previous: psio.fixedBytes(32),
});
/** The node's event for `block`, as it lies on the socket. */
const blockBody = (block: number, time: number, service = TRANSACT, type = (1n << 56n) | BLOCK_EVENT_BIT) =>
    UiEventBody.encode({
        service,
        type,
        data: BlockEvent.encode({ blockNum: block, time: BigInt(time), producer: 5n, commitNum: block - 1, blockId: new Uint8Array(32).fill(1), previous: new Uint8Array(32).fill(2) }),
    });

describe("the codec", () => {
    it("reads the block's number and its time, in microseconds, from the node's block event", () => {
        expect(socketCodec.blockEvent(blockBody(41, TIME), TRANSACT)).toEqual({ block: 41, time: TIME });
    });
    it("reads nothing from another service's event or another of transact's", () => {
        expect(socketCodec.blockEvent(blockBody(41, TIME, 78n), TRANSACT)).toBeUndefined();
        expect(socketCodec.blockEvent(blockBody(41, TIME, TRANSACT, (1n << 56n) | 2n), TRANSACT)).toBeUndefined();
    });
});

type Fake = SocketLike & { sent: unknown[] };
/** A socket whose messages are given unpacked; a body under subscription 0 is a block event if it is one of `blocks`. */
const played = () => {
    const sockets: Fake[] = [];
    const messages = new WeakMap<ArrayBuffer, unknown>();
    const blocks = new Map<Uint8Array, { block: number; time: number }>();
    const deps = {
        codec: { pack: (r: unknown) => r, unpack: (data: ArrayBuffer) => messages.get(data), blockEvent: (body: Uint8Array) => blocks.get(body) } as never,
        accountNumber: () => 1n,
        connect: () => {
            const fake = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [] as unknown[], close: () => undefined } as unknown as Fake;
            fake.send = (data: unknown) => void fake.sent.push(data);
            sockets.push(fake);
            return fake;
        },
    };
    const say = (message: unknown) => {
        const data = new ArrayBuffer(1);
        messages.set(data, message);
        sockets[sockets.length - 1].onmessage!({ data });
    };
    /** The node's notice of `block`: its block event, under subscription 0. */
    const published = (block: number, time: number) => {
        const body = new Uint8Array(1);
        blocks.set(body, { block, time });
        say({ type: "events", sub: 0, block, bodies: [body] });
    };
    return { deps, sockets, say, published };
};

describe("the event socket", () => {
    it("tells the head with the block's time", () => {
        const node = played();
        const heads: [number, number][] = [];
        const socket = createEventSocket(
            { ...node.deps, token: () => "t", setTimeout: () => 0 },
            { state: () => undefined, head: (block, time) => void heads.push([block, time]), answer: () => undefined, events: () => undefined, ended: () => undefined },
        );
        socket.start();
        node.sockets[0].onopen!({});
        node.published(41, TIME);
        node.published(42, TIME + 1_000_000);
        expect(heads).toEqual([
            [41, TIME],
            [42, TIME + 1_000_000],
        ]);
    });
});

const made = () => {
    const node = played();
    const replies: { id: number; method: string; value: any }[] = [];
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        token: () => "the-token",
        session: 1,
        vouches: memoryVouches(),
        subscribed: memorySubscribed(),
        broker: () => new Promise(() => undefined),
        loadPlugin: () => new Promise(() => undefined),
        headStamp: async () => 0,
        enteredAs: async () => "alice",
        socket: node.deps,
        now: () => 0,
        setTimeout: (run: () => void) => setTimeout(run, 0),
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as { hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
    inner.answer = (id, method, json) => void replies.push({ id, method, value: JSON.parse(json) });
    let last = 100;
    const call = (args: unknown, app = "trade") => {
        const id = ++last;
        inner.hostCall({ id, from: app, app, origin: app, root: 0, notification: false, confirm: false, method: "subscribe", json: JSON.stringify(args) } as HostCall);
        return id;
    };
    return { ...node, call, replies, to: (id: number) => replies.filter((r) => r.id === id).map((r) => r.value) };
};
const turn = () => new Promise((r) => setTimeout(r, 0));

describe("the host", () => {
    it("a subscriber to the HEAD is told every block with its time; its first reply has none", async () => {
        const host = made();
        const head = host.call({ request: { content_type: "application/x-psibase-head", body: "" } });
        host.sockets[0].onopen!({});
        host.published(41, TIME);
        host.published(42, TIME + 1_000_000);
        expect(host.to(head)).toEqual([
            { block: 0, answer: "", events: [], time: null },
            { block: 41, answer: null, events: [], time: TIME },
            { block: 42, answer: null, events: [], time: TIME + 1_000_000 },
        ]);
    });

    it("a service's subscriber: the answer and a message with events say no time; a block that held nothing for it comes with its time; a block it had events of is not said again", async () => {
        const host = made();
        const head = host.call({ request: { content_type: "application/x-psibase-head", body: "" } });
        const own = host.call({ request: { content_type: "application/graphql", body: toHex(new TextEncoder().encode("{ markets }")) } });
        await turn();
        host.sockets[0].onopen!({});
        const sub = (host.sockets[0].sent.find((m) => (m as { query?: { sub: number } }).query) as { query: { sub: number } }).query.sub;
        host.say({ type: "result", sub, block: 40, status: 200, body: new Uint8Array([1]) });
        // Block 41 holds a transaction of the service: its events come when it is applied, THEN the block's notice.
        host.say({ type: "events", sub, block: 41, bodies: [new Uint8Array([7])] });
        host.published(41, TIME);
        // Block 42 holds nothing for the service.
        host.published(42, TIME + 1_000_000);
        expect(host.to(own)).toEqual([
            { block: 40, answer: "01", events: [], time: null },
            { block: 41, answer: null, events: ["07"], time: null },
            { block: 42, answer: null, events: [], time: TIME + 1_000_000 },
        ]);
        // The same plugin's HEAD stream says the time of block 41: joined by the block's number.
        expect(host.to(head).slice(1)).toEqual([
            { block: 41, answer: null, events: [], time: TIME },
            { block: 42, answer: null, events: [], time: TIME + 1_000_000 },
        ]);
    });
});
