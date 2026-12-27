// @vitest-environment node
// A plugin's query sent as pql (a GraphQL query compiled against the schema
// its service publishes, answered in pssz) is carried by the host exactly as
// GraphQL text is: to the door of its content type on the plugin's own
// service (door.ts: `/pql`, and `/pql-schema` for the schema), as the user,
// with the floor, the answer's bytes as they are and the block they are of;
// and on the event socket for a subscription. The rules are those of
// rust/clpsi (node.rs `read`, driver.rs `subscription`).
import { afterEach, describe, expect, it, vi } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import type { HostCall } from "./broker";
import { socketCodec } from "./codec";
import { type Environment, makeDeps } from "./deps";
import { PQL, PQL_SCHEMA, door } from "./door";
import { ClientHost, type HostDeps, type Stamped, toHex } from "./host";
import { memorySubscribed } from "./subscribed";

const turns = () => new Promise((r) => setTimeout(r, 5));
const ID = "ab".repeat(32);
/** A pql request's bytes: no text. */
const compiled = new Uint8Array([0xff, 0x00, 0xc3, 0x28, 0x80]);

describe("the doors of a plugin's query", () => {
    it("are `/pql` and `/pql-schema` for the two pql content types, and `/graphql` for everything else", () => {
        // (The request says its own type on the wire, gofractally/psibase#3275: no longer "bytes of some kind".)
        expect(door(PQL)).toEqual({ method: "POST", path: "/pql", contentType: "application/x-pql" });
        expect(door(PQL_SCHEMA)).toEqual({ method: "GET", path: "/pql-schema" });
        for (const other of ["application/graphql", "application/json", "", "/pql", "application/x-pql; path=/native"]) expect(door(other)).toBeUndefined();
    });
});

describe("a pql query over HTTP (deps.ts)", () => {
    afterEach(() => vi.unstubAllGlobals());

    /** The node's sign that the token a request came with is no session (host/passed-over.ts). */
    const SIGN = 'Bearer error="invalid_token"';
    /** A node that answers every request with `status`, and with `challenges` as its `WWW-Authenticate` (none unless given). */
    const node = async (status = 200, challenges: string | null = null) => {
        const sent: { url: string; method: string; headers: Record<string, string>; body: unknown }[] = [];
        const refused = vi.fn();
        vi.stubGlobal(
            "fetch",
            vi.fn(async (url: string, init?: { method?: string; headers?: Record<string, string>; body?: unknown }) => {
                sent.push({ url, method: init?.method ?? "GET", headers: init?.headers ?? {}, body: init?.body });
                return {
                    ok: status >= 200 && status < 300,
                    status,
                    headers: { get: (name: string) => ({ "Psibase-Block": "50", "Psibase-Block-Id": ID, "WWW-Authenticate": challenges })[name] ?? null },
                    arrayBuffer: async () => new Uint8Array([0, 9, 8]).buffer,
                    text: async () => "no",
                };
            }),
        );
        const deps = await makeDeps({
            user: "alice",
            token: () => "a-token",
            chain: "c0ffee",
            session: 1,
            sibling: (app, path) => `https://${app}.example${path}`,
            submit: async () => ({ id: "", block: 0, floor: 0 }),
            refused,
            outside: () => Promise.reject(new Error("no outside request in this test")),
            log: () => undefined,
        } as Environment);
        return { deps, sent, refused };
    };

    it("is POSTed to the service's `/pql` as bytes, with the user's session and the floor; the answer's bytes come back with their block", async () => {
        const { deps, sent } = await node();
        const answer = await deps.read("forum", PQL, compiled, 49);
        expect(answer).toEqual({ body: new Uint8Array([0, 9, 8]), block: 50, id: ID });
        expect(await deps.query("forum", PQL, compiled)).toEqual(new Uint8Array([0, 9, 8]));
        expect(sent).toEqual([
            {
                url: "https://forum.example/pql",
                method: "POST",
                headers: { "Content-Type": "application/x-pql", Authorization: "Bearer a-token", "Psibase-At-Least-Block": "49" },
                body: compiled,
            },
            { url: "https://forum.example/pql", method: "POST", headers: { "Content-Type": "application/x-pql", Authorization: "Bearer a-token" }, body: compiled },
        ]);
    });
    it("the schema is fetched from the service's `/pql-schema`, with the session and no body", async () => {
        const { deps, sent } = await node();
        expect(await deps.query("forum", PQL_SCHEMA, new Uint8Array())).toEqual(new Uint8Array([0, 9, 8]));
        expect(sent).toEqual([{ url: "https://forum.example/pql-schema", method: "GET", headers: { Authorization: "Bearer a-token" }, body: undefined }]);
        await expect(deps.query("forum", PQL_SCHEMA, compiled)).rejects.toThrow(/^host: a query for application\/x-pql-schema has no body/);
        expect(sent.length).toBe(1);
    });
    it("GraphQL text for a service with no pql schema still goes to `/graphql` with its own content type (pql.test.ts: one that has a schema)", async () => {
        const { deps, sent } = await node();
        await deps.read("tokens", "application/graphql", new TextEncoder().encode("{ q }"));
        await deps.read("tokens", "application/graphql", new TextEncoder().encode("{ q }"));
        // Asked once whether it has a schema (what this node answers is none), then text as ever.
        expect(sent.map((s) => [s.url, s.method, s.headers["Content-Type"]])).toEqual([
            ["https://tokens.example/pql-schema", "GET", undefined],
            ["https://tokens.example/graphql", "POST", "application/graphql"],
            ["https://tokens.example/graphql", "POST", "application/graphql"],
        ]);
    });
    it("a refusal is told as for text: a sign-in the node no longer takes where the answer carries the node's sign, and any other answer with its status and words", async () => {
        const gone = await node(401, SIGN);
        await expect(gone.deps.read("forum", PQL, compiled)).rejects.toThrow(/^not-signed-in: /);
        expect(gone.refused).toHaveBeenCalledTimes(1);
        // The same status with no sign, under the token: the service's own word, and nobody is told that a sign-in ended.
        const own = await node(401);
        await expect(own.deps.read("forum", PQL, compiled)).rejects.toThrow(/^refused: the node refused the query \(401\): no/);
        expect(own.refused).toHaveBeenCalledTimes(0);
        const bad = await node(404);
        await expect(bad.deps.query("forum", PQL_SCHEMA, new Uint8Array())).rejects.toThrow(/^refused: the node refused the query \(404\): no/);
    });
});

/** A host whose node answers every read with `answer`, and whose event socket keeps what it is sent. */
const made = (answer: Stamped) => {
    const reads: { app: string; contentType: string; body: Uint8Array }[] = [];
    const replies: { id: number; method: string; json: string }[] = [];
    const sockets: { onopen: ((e: unknown) => void) | null; sent: any[] }[] = [];
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        token: () => "the-token",
        subscribed: memorySubscribed(),
        read: async (app: string, contentType: string, body: Uint8Array) => (reads.push({ app, contentType, body }), answer),
        query: async () => {
            throw new Error("a plugin's read is not made unstamped");
        },
        socket: {
            // What is sent is kept as it was given: the packing is the codec's own test, below.
            codec: { pack: (request: unknown) => request, unpack: () => ({ type: "subscribed" }), blockEvent: () => undefined },
            accountNumber: () => 1n,
            connect: () => {
                const socket = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [] as any[], send: (data: unknown) => void socket.sent.push(data), close: () => undefined };
                sockets.push(socket);
                return socket;
            },
        },
        now: () => 0,
        setTimeout: (run: () => void) => queueMicrotask(run),
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as { hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
    inner.answer = (id, method, json) => void replies.push({ id, method, json });
    let last = 100;
    const call = (method: string, args: unknown) => {
        const id = ++last;
        inner.hostCall({ id, from: "forum", app: "forum", origin: "forum", root: 7, notification: false, confirm: false, method, json: JSON.stringify(args) } as unknown as HostCall);
        return id;
    };
    const answerTo = async (id: number) => {
        for (let i = 0; i < 200 && !replies.some((a) => a.id === id); ++i) await turns();
        const found = replies.find((a) => a.id === id)!;
        return { method: found.method, value: JSON.parse(found.json) };
    };
    return { call, answerTo, reads, sockets, replies };
};

describe("a plugin's pql query through the host (host.ts)", () => {
    const request = { content_type: PQL, body: toHex(compiled) };

    it("`read`: the request's bytes go to the plugin's own service as pql, and the answer's bytes come back with their block", async () => {
        const h = made({ body: new Uint8Array([0, 9, 8]), block: 41, id: ID });
        expect(await h.answerTo(h.call("read", { request }))).toEqual({ method: "ok", value: { body: "000908", block: { number: 41, id: ID } } });
        expect(await h.answerTo(h.call("read_at", { request, at_least: 40 }))).toEqual({ method: "ok", value: { body: "000908", block: { number: 41, id: ID } } });
        expect(h.reads).toEqual([
            { app: "forum", contentType: PQL, body: compiled },
            { app: "forum", contentType: PQL, body: compiled },
        ]);
    });
    it("`query` of the schema: the schema's bytes", async () => {
        const h = made({ body: new Uint8Array([7, 7]), block: 41, id: ID });
        expect(await h.answerTo(h.call("query", { request: { content_type: PQL_SCHEMA, body: "" } }))).toEqual({ method: "ok", value: "0707" });
        expect(h.reads).toEqual([{ app: "forum", contentType: PQL_SCHEMA, body: new Uint8Array() }]);
    });
    it("`subscribe`: the socket is asked for the service's `/pql` with the request's bytes; text is asked as it always was", async () => {
        const h = made({ body: new Uint8Array(), block: 0 });
        h.call("subscribe", { request });
        await turns();
        h.sockets[0].onopen!({});
        expect(h.sockets[0].sent.filter((m) => m.query).map((m) => m.query)).toEqual([
            { sub: 1, service: 1n, target: "/pql", body: compiled, contentType: "application/x-pql" },
        ]);
        const text = made({ body: new Uint8Array(), block: 0 });
        text.call("subscribe", { request: { content_type: "application/graphql", body: toHex(new TextEncoder().encode("{ q }")) } });
        await turns();
        text.sockets[0].onopen!({});
        expect(text.sockets[0].sent.filter((m) => m.query).map((m) => m.query)).toEqual([{ sub: 1, service: 1n, target: "/graphql", body: "{ q }" }]);
    });
    it("`subscribe` to what is fetched (the schema) or to a content type with no door is refused, and nothing is connected", async () => {
        for (const content_type of [PQL_SCHEMA, "application/json"]) {
            const h = made({ body: new Uint8Array(), block: 0 });
            const got = await h.answerTo(h.call("subscribe", { request: { content_type, body: "" } }));
            expect(got).toEqual({ method: "error", value: `host: the event socket does not carry ${content_type}` });
            expect(h.sockets.length).toBe(0);
        }
    });
});

describe("a query packed for the event socket (codec.ts)", () => {
    // The node's record, as services/local/XEvents.hpp declares it: the body a string.
    const { record, optional, utf8, u8, u32, u64 } = psio;
    const NodesQuery = record("EventQueryRequest", {
        sub: u32,
        service: u64,
        target: utf8,
        method: optional(utf8),
        contentType: optional(utf8),
        body: optional(utf8),
        mask: optional(u64),
        kinds: optional(u8),
    });
    const Nodes = record("EventSocketRequest", { token: optional(utf8), unsubscribe: optional(psio.list(u64)), subscribe: optional(psio.list(u64)), query: optional(NodesQuery) });
    const nodes = (query: object) => Nodes.encodeChecked({ token: null, unsubscribe: null, subscribe: null, query: { method: null, mask: null, kinds: null, ...query } as never });

    it("GraphQL text is packed byte for byte as the node's string body", () => {
        const packed = socketCodec.pack({ query: { sub: 17, service: 5n, target: "/graphql", body: "{ mine } ψ" } });
        expect(toHex(packed)).toBe(toHex(nodes({ sub: 17, service: 5n, target: "/graphql", contentType: null, body: "{ mine } ψ" })));
    });
    it("a pql request's bytes, which are no text, are in the message as they are, with the door and the content type", () => {
        // (The door and the type are the ones door.ts names for a pql request: what the host hands the socket.)
        const to = door(PQL)!;
        const packed = socketCodec.pack({ query: { sub: 18, service: 5n, target: to.path, body: compiled, contentType: to.contentType } });
        const hex = toHex(packed);
        expect(hex).toContain(toHex(compiled));
        expect(hex).toContain(toHex(new TextEncoder().encode("/pql")));
        expect(hex).toContain(toHex(new TextEncoder().encode("application/x-pql")));
        // Bytes that ARE text are packed as that text is: the two forms of a body are one on the wire.
        const ascii = new TextEncoder().encode("{ q }");
        expect(toHex(socketCodec.pack({ query: { sub: 1, service: 5n, target: "/graphql", body: ascii } }))).toBe(toHex(socketCodec.pack({ query: { sub: 1, service: 5n, target: "/graphql", body: "{ q }" } })));
    });
});
