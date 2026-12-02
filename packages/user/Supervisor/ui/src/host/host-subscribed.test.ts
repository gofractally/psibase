// @vitest-environment node
// The event socket's connection is opened AHEAD of a plugin's first
// subscription only for an app whose plugin subscribed the last time it ran
// here (subscribed.ts): what the host remembers, and what it does with it.
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import { ClientHost, type HostDeps, toHex } from "./host";
import { memorySubscribed } from "./subscribed";
import { memoryVouches } from "./vouches";

const turns = () => new Promise((r) => setTimeout(r, 5));

const made = (user: string, known: string[]) => {
    const connections: object[] = [];
    const subscribed = memorySubscribed(known);
    const host = new ClientHost({
        user,
        chain: "c0ffee",
        token: () => (user ? "the-token" : undefined),
        vouches: memoryVouches(),
        subscribed,
        // (Neither file arrives in these tests: what is looked at happens while they are on their way.)
        broker: () => new Promise(() => undefined),
        loadPlugin: () => new Promise(() => undefined),
        socket: {
            codec: { pack: (request: unknown) => request, unpack: () => ({ type: "subscribed" }), blockEvent: () => undefined },
            accountNumber: () => 1n,
            connect: () => {
                const socket = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, send: () => undefined, close: () => undefined };
                connections.push(socket);
                return socket;
            },
        },
        now: () => 0,
        setTimeout: () => 0,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as { hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
    inner.answer = () => undefined;
    const subscribe = (app: string) =>
        inner.hostCall({
            id: 1,
            from: app,
            app,
            origin: app,
            root: 7,
            notification: false,
            confirm: false,
            method: "subscribe",
            json: JSON.stringify({ request: { content_type: "application/graphql", body: toHex(new TextEncoder().encode("{ q }")) } }),
        } as unknown as HostCall);
    return { host, connections, subscribed, subscribe };
};

describe("the connection opened ahead of a plugin's first subscription", () => {
    it("is opened while the plugin's file is on its way, for an app whose plugin subscribed last time", async () => {
        const { host, connections } = made("alice", ["tokens2"]);
        void host.plugin("tokens2");
        await turns();
        expect(connections.length).toBe(1);
    });

    it("is NOT opened for an app nothing is known of, nor for one known not to subscribe: no connection for a plugin that will not use it", async () => {
        const { host, connections } = made("alice", ["tokens2"]);
        void host.plugin("profiles");
        await turns();
        expect(connections.length).toBe(0);
    });

    it("is not opened for a guest, whatever is remembered (a guest is told of blocks only)", async () => {
        const { host, connections } = made("", ["tokens2"]);
        void host.plugin("tokens2");
        await turns();
        expect(connections.length).toBe(0);
    });

    it("is not opened once the host is over", async () => {
        const { host, connections } = made("alice", ["tokens2"]);
        void host.plugin("tokens2");
        host.end();
        await turns();
        expect(connections.length).toBe(0);
    });

    it("a plugin's subscription to its service is what is remembered: the app, and nothing else", async () => {
        const { subscribed, subscribe, connections } = made("alice", []);
        subscribe("tokens2");
        await turns();
        expect(subscribed.all()).toEqual(["tokens2"]);
        // (And that subscription made the one connection, as before.)
        expect(connections.length).toBe(1);
    });

    it("a guest's subscription is refused and nothing is remembered of it", async () => {
        const { subscribed, subscribe } = made("", []);
        subscribe("tokens2");
        await turns();
        expect(subscribed.all()).toEqual([]);
    });
});
