// @vitest-environment node
// A SUBSCRIPTION'S ANSWER THAT IS A REFUSAL (host.ts, the event socket's `answer`): the service answered the plugin's
// query with a status other than 200. What the host does with the subscription then, beside holding the app's next
// one (host-let-go.test.ts):
//
//   - THE NODE IS TOLD, AT ONCE. The node answers a query and then makes the socket's filter for the query's service
//     under the query's number, whatever the answer's status (packages/local/XEvents/src/XEvents.cpp `recv`): left
//     there, every event of that service is sent to this socket for a subscription nobody holds. So the host has the
//     socket send the service's `unsubscribe`; or, for a service the host itself listens to, that service's one
//     filter in the subscription's place (events.ts `unsubscribe`, `putBack`), which ends the subscription's and
//     keeps the listeners'.
//   - THE PLUGIN IS TOLD THE STATUS AND THE SERVICE'S WORDS: its call fails as `refused`, "the node refused the query
//     (<status>): <words>" (refused-query.ts).
//
// A 401 IS A STATUS LIKE ANY OTHER HERE, and that is this host's rule: the subscription is let go of, the node is
// told and the plugin is told, as at a 403. It follows from how this host speaks on the socket: its token goes once,
// with a connection's first request, and no query's message brings one (events.ts `opened`, `sendQuery`); a sign-in
// that ended reaches it as the socket's close (events.ts `tokenRefused`), not as a query's answer. So a 401 that
// answers one of its queries is the service's own word, with the filter made like after any answer.
import { describe, expect, it } from "vitest";

import { accountNumber } from "../sign-in/account-keys";
import type { HostCall } from "./broker";
import { KIND_UI } from "./codec";
import { type Channel, ClientHost, type HostDeps, toHex } from "./host";
import { memorySubscribed } from "./subscribed";
import { channelOf } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 5));

/** A smallest client plugin (wasm-module.test.ts): memory, alloc, deliver, schema, contract (it says 4), _initialize. */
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
        ...section(10, [5, ...[4, 0, 0x41, 4, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b]]),
    ]);
};

type Reply = { id: number; method: string; value: unknown };

/**
 * A host of alice with an event socket that keeps what it is sent, AS IT WAS GIVEN (each service under its own
 * account number), and says what the test gives it. Its plugins are played: a test makes their host calls.
 */
const made = () => {
    const messages = new WeakMap<ArrayBuffer, unknown>();
    const sockets: { onopen: ((e: unknown) => void) | null; onmessage: ((e: unknown) => void) | null; sent: any[] }[] = [];
    const replies: Reply[] = [];
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        session: 1,
        token: () => "the-token",
        subscribed: memorySubscribed(),
        loadPlugin: async () => new WebAssembly.Module(smallest() as BufferSource),
        read: async () => {
            throw new Error("nothing is read in this test");
        },
        query: async () => {
            throw new Error("nothing is read in this test");
        },
        socket: {
            codec: { pack: (request: unknown) => request, unpack: (data: ArrayBuffer) => messages.get(data), blockEvent: () => undefined },
            accountNumber,
            connect: () => {
                const socket = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [] as any[], send: (data: unknown) => void socket.sent.push(data), close: () => undefined };
                sockets.push(socket);
                return socket;
            },
        },
        now: () => 1_000_000,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    // (No broker in this test: a plugin that started is listed and says nothing; a page's call and its live query are taken and not answered.)
    const nothing = { log: [], outside: [], hostCalls: [], nextDeadline: 0 };
    let requests = 0;
    const taken = () => ({ ...nothing, error: null, request: ++requests });
    const inner = host as unknown as { start(): Promise<void>; broker: unknown; hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
    inner.start = async () => void (inner.broker = { listen: () => undefined, addPlugin: () => nothing, setFuelApp: () => undefined, call: taken, callShown: taken, live: taken, cancel: () => nothing });
    inner.answer = (id, method, json) => void replies.push({ id, method, value: JSON.parse(json) });
    let last = 100;
    /** The plugin of `app` makes a host call, of its own accord. */
    const call = (app: string, method: string, args: unknown) => {
        const id = ++last;
        inner.hostCall({ id, from: app, app, origin: app, root: 0, notification: false, method, json: JSON.stringify(args) } as unknown as HostCall);
        return id;
    };
    /** The node says `message` on the socket. */
    const said = (message: unknown) => {
        const data = new ArrayBuffer(1);
        messages.set(data, message);
        sockets[sockets.length - 1].onmessage!({ data });
    };
    /** A page of `app`. */
    const page = (app: string): Channel => channelOf({ app, page: true, send: () => undefined });
    return { host, call, said, page, sockets, replies };
};

const request = { content_type: "application/graphql", body: toHex(new TextEncoder().encode("{ wallet }")) };

/**
 * A page of `app` is open, its plugin subscribes to its service's query, the node says the socket is subscribed and
 * answers the query `status` with `body`. `sent`: what the socket was sent BECAUSE OF THAT ANSWER.
 */
const refused = async (app: string, status: number, body: string) => {
    const h = made();
    h.host.attach(h.page(app));
    await turns();
    const subscribe = h.call(app, "subscribe", { request });
    await turns();
    h.sockets[0].onopen!({});
    h.said({ type: "subscribed", block: 10 });
    const asked = h.sockets[0].sent.filter((m) => m.query).map((m) => ({ sub: m.query.sub, service: m.query.service }));
    const before = h.sockets[0].sent.length;
    h.said({ type: "result", sub: 1, block: 10, status, body: new TextEncoder().encode(body) });
    await turns();
    return { h, subscribe, asked, sent: h.sockets[0].sent.slice(before) };
};

/** The answers that are refusals: a service's own "no", and a 401, which is no other thing to this host (see the head). */
const REFUSALS = [
    { status: 403, body: "permission denied" },
    { status: 401, body: "sign-in required" },
];
/** `tokens`: a service nobody but the plugin listens to. `sites`: one the host itself listens to (site-changed.ts). */
const SERVICES = [
    { app: "tokens", how: "an unsubscribe of the service", told: { unsubscribe: [accountNumber("tokens")] } },
    // (The one filter of the host's own listeners of `sites`: its changed-file event, and nothing else of the service.)
    { app: "sites", how: "the merged filter in its place", told: { subscribe: [{ service: accountNumber("sites"), mask: 1n, kinds: KIND_UI }] } },
];
const CASES = REFUSALS.flatMap((refusal) => SERVICES.map((service) => ({ ...refusal, ...service })));

describe("a plugin's subscription whose query its service answers with a status other than 200", () => {
    it.each(CASES)("answered $status by $app: THE NODE IS TOLD, at once and once: $how", async ({ app, status, body, told }) => {
        const { asked, sent } = await refused(app, status, body);
        // (`asked`: the one query the node was asked, of that service, under the number its answer came under.)
        // FAULT CAUGHT: the subscription is let go of here and the socket is not told: the filter the node made after
        // its answer stays, and that service's events go on arriving for nobody. And: another service is named.
        expect({ asked, sent }).toEqual({ asked: [{ sub: 1, service: accountNumber(app) }], sent: [told] });
    });

    it.each(CASES)("answered $status by $app: THE PLUGIN IS TOLD the status and the service's words, as a refusal", async ({ app, status, body }) => {
        const { h, subscribe } = await refused(app, status, body);
        // FAULT CAUGHT: the plugin's call is failed in other words, or with another answer's status or body.
        expect(h.replies).toEqual([{ id: subscribe, method: "error", value: `refused: the node refused the query (${status}): ${body}` }]);
    });
});
