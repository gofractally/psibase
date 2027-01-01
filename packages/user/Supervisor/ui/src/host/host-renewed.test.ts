// @vitest-environment node
// THE SEQUENCE that told a page "stale: lost: the sign-in was renewed" when
// nothing of that page's was lost (e2e/client-host.mjs, the step after
// "A SIGN-IN RENEWED", once in three runs), as the node's log of that run has it:
//
//   1. One user, pages of two apps (a wallet and a shop), ONE host. The host
//      holds one token: the one a frame stated, here the wallet's.
//   2. The user logs out of the wallet in this browser and enters it again.
//      The node RETIRES the wallet's old token; the shop is still entered, so
//      the host goes on, and nobody tells it: it sends its token only with a
//      plugin's file and a plugin's query, and it asked for neither.
//   3. A page of a THIRD app opens. The host asks for that app's plugin with
//      the retired token: 401. The frames are asked for the token, one states
//      a token the node takes (4 ms later, in that run), the host is told
//      (`renewed`), the page is served again: 200.
//
// What the pages were told on head 2f9cdcb3b: the event socket was made
// again THROUGH ITS FAILURE PATH (a pause of a second, the state "stale"
// with the reason "lost: the sign-in was renewed"), so the wallet's and the
// shop's pages went stale for a second, and the third app's page, whose
// plugin started inside that second, was told that state FIRST.
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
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

const made = () => {
    let token = "the wallet's first token";
    const retired = new Set<string>();
    const connections: Fake[] = [];
    const timers: { run: () => void; ms: number }[] = [];
    const asked: string[] = [];
    /** The node: a file is given to a token it takes, and refused to a retired one (deps.ts turns 401 into this failure, having asked the frames). */
    const loadPlugin = async (app: string) => {
        asked.push(`${app} with ${token}`);
        if (retired.has(token)) {
            refused();
            throw new Error("not-signed-in: the network no longer takes this sign-in");
        }
        return new WebAssembly.Module(smallest() as BufferSource);
    };
    /** What remote.ts does when the node refused the token: the frames are asked, and a frame's answer arrives a few turns later. */
    let refused = () => undefined as void;
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        session: 1,
        token: () => token,
        subscribed: memorySubscribed([]),
        loadPlugin,
        socket: {
            codec: { pack: (request: unknown) => request, unpack: () => ({ type: "subscribed" }), blockEvent: () => undefined },
            accountNumber: () => 1n,
            connect: () => {
                const socket: Fake = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [], closed: false, send: (d) => void socket.sent.push(d), close: () => void (socket.closed = true) };
                connections.push(socket);
                return socket;
            },
        },
        now: () => 0,
        setTimeout: (run: () => void, ms: number) => timers.push({ run, ms }),
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    // (No broker in this test: a plugin that started is listed, and says nothing.)
    const nothing = { log: [], outside: [], hostCalls: [], nextDeadline: 0 };
    const inner = host as unknown as { start(): Promise<void>; broker: unknown; hostCall(call: HostCall): void; answer(): void };
    inner.start = async () => void (inner.broker = { listen: () => undefined, addPlugin: () => nothing });
    inner.answer = () => undefined;
    refused = () =>
        void setTimeout(() => {
            token = "the wallet's second token";
            host.renewed();
        }, 2);
    /** A page of `app`; with `shows`, the channel of a frame that shows one stored action of it, as the dock names it on this host. */
    const page = (app: string, shows: Partial<Channel> = {}) => {
        const said: Payload[] = [];
        const channel: Channel = channelOf({ app, ...shows, send: (payload) => void said.push(payload) });
        const states = () => said.flatMap((p) => (p.kind === "state" ? [`${p.state.status}${p.state.reason ? `: ${p.state.reason}` : ""}`] : []));
        return { channel, states };
    };
    const subscribe = (app: string) =>
        inner.hostCall({
            id: 1,
            from: app,
            app,
            origin: app,
            root: 7,
            notification: false,
            method: "subscribe",
            json: JSON.stringify({ request: { content_type: "application/graphql", body: toHex(new TextEncoder().encode("{ q }")) } }),
        } as unknown as HostCall);
    return { host, page, subscribe, connections, timers, asked, retire: () => retired.add(token), token: () => token };
};

describe("a token the node retired while the host held it, found out by a third app's page", () => {
    it("NO page is told `stale` or `lost`: the pages that were live are `starting` while the socket is made again as the new token says, and the new page is `starting` until it is live", async () => {
        const h = made();
        // 1. the wallet's page and the shop's, live; the wallet's plugin follows its service on the socket.
        const wallet = h.page("tokens");
        const shop = h.page("echo");
        h.host.attach(wallet.channel);
        h.host.attach(shop.channel);
        await turns();
        h.subscribe("tokens");
        h.connections[0].onopen({});
        h.connections[0].onmessage({ data: new ArrayBuffer(1) });
        expect(wallet.states().at(-1)).toBe("live");
        expect(shop.states().at(-1)).toBe("live");
        expect(h.connections[0].sent[0].token).toBe("the wallet's first token");
        const before = [wallet.states().length, shop.states().length];

        // 2. the wallet is logged out and entered again: the node retires the token the host holds. Nobody tells the host.
        h.retire();

        // 3. a page of a third app.
        const other = h.page("echob");
        h.host.attach(other.channel);
        await turns();
        expect(h.asked.slice(-2)).toEqual(["echob with the wallet's first token", "echob with the wallet's second token"]);

        // The new connection is there AT ONCE (no pause), and says the new token when it opens.
        expect(h.connections.length).toBe(2);
        expect(h.connections[0].closed).toBe(true);
        // While it has not spoken: nobody is stale; every page is "starting".
        expect(other.states()).toEqual(["starting", "starting", "starting"]);
        expect(wallet.states().slice(before[0])).toEqual(["starting"]);
        expect(shop.states().slice(before[1])).toEqual(["starting"]);
        h.connections[1].onopen({});
        expect(h.connections[1].sent[0].token).toBe("the wallet's second token");
        h.connections[1].onmessage({ data: new ArrayBuffer(1) });
        for (const p of [wallet, shop, other]) {
            expect(p.states().at(-1)).toBe("live");
            expect(p.states().some((s) => /stale|lost|renewed|not-signed-in/.test(s))).toBe(false);
        }
        // What the first serving of the third page would have said is not said later either.
        for (const t of h.timers) t.run();
        expect(other.states().some((s) => /stale|not-signed-in/.test(s))).toBe(false);
    });

    it("A CHANNEL THAT SHOWS ONE STORED ACTION is told what a page is told: one that was live is `starting` while the socket is made again and `live` after; one whose app's plugin was refused with the retired token is served again with the new one", async () => {
        const h = made();
        const SHOWS = { shell: "home", ticket: 7n, session: 1 };
        // 1. the wallet's page, live, its plugin following its service; and a frame that shows a stored action of the shop, live.
        const wallet = h.page("tokens");
        const shop = h.page("echo", SHOWS);
        h.host.attach(wallet.channel);
        h.host.attach(shop.channel);
        await turns();
        h.subscribe("tokens");
        h.connections[0].onopen({});
        h.connections[0].onmessage({ data: new ArrayBuffer(1) });
        const before = shop.states().length;
        // 2. the token is retired; 3. a frame that shows a stored action of a third app, whose plugin is asked for with it.
        h.retire();
        const other = h.page("echob", { ...SHOWS, ticket: 8n });
        h.host.attach(other.channel);
        await turns();
        h.connections[1].onopen({});
        h.connections[1].onmessage({ data: new ArrayBuffer(1) });
        expect([shop.states().slice(0, before), shop.states().slice(before)]).toEqual([
            ["starting", "live"],
            ["starting", "live"],
        ]);
        // (What the first serving of the third app's frame would have said, were it not served again, is said when its time is up.)
        for (const t of h.timers) t.run();
        expect([h.asked.slice(-2), other.states()]).toEqual([
            ["echob with the wallet's first token", "echob with the wallet's second token"],
            ["starting", "starting", "starting", "live"],
        ]);
    });
});
