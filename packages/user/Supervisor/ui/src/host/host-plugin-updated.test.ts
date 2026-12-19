// @vitest-environment node
// AN APP'S CLIENT PLUGIN THAT WAS UPGRADED ON THE NETWORK REACHES THE PAGE
// (gofractally/psibase#2705). A host is one for a user and a chain, shared by
// every tab of the network, and lives as long as one of them is open: the
// plugin it started for an app was the one it ran until the last tab closed,
// whatever the app's site served by then.
//
// What stands for the network here: a node that serves each app's file with
// its content id (`ETag`) and the block the answer is of, and that tells of a
// changed site on the event socket, in the bytes the services write; and a
// broker that says which module answers a call.
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { accountNumber } from "../sign-in/account-keys";
import type { HostCall, Outcome, Outside } from "./broker";
import { type SocketRequest, socketCodec } from "./codec";
import { type Channel, ClientHost, type HostDeps, type Payload } from "./host";
import { memorySubscribed } from "./subscribed";

const { record, field, list, nested, variant, bytes, fixedBytes, utf8, u16, u32, u64 } = psio;

/** Until `check` holds: the turns in between are the host's own (a module is compiled off this thread). */
export const until = async (check: () => boolean, what: string) => {
    const deadline = Date.now() + 5000;
    while (!check()) {
        if (Date.now() > deadline) throw new Error(`never: ${what}`);
        await new Promise((r) => setTimeout(r, 1));
    }
};
/** What is already on its way has happened: for what must NOT follow. */
export const idle = async () => {
    for (let i = 0; i < 4; ++i) await new Promise((r) => setTimeout(r, 0));
};

/** A smallest client plugin (wasm-module.test.ts) whose schema is `version` bytes long: which file a module was made from can be read off it. */
export const pluginFile = (version: number): Uint8Array => {
    const text = (s: string) => [s.length, ...new TextEncoder().encode(s)];
    const section = (id: number, body: number[]) => [id, body.length, ...body];
    const exported = (name: string, kind: number, index: number) => [...text(name), kind, index];
    const exports = [exported("memory", 2, 0), exported("alloc", 0, 1), exported("deliver", 0, 2), exported("schema", 0, 3), exported("_initialize", 0, 4)];
    return Uint8Array.from([
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        ...section(1, [4, 0x60, 0, 1, 0x7f, 0x60, 1, 0x7f, 1, 0x7f, 0x60, 2, 0x7f, 0x7f, 0, 0x60, 0, 0]),
        ...section(3, [5, 0, 1, 2, 1, 3]),
        ...section(5, [1, 0, 1]),
        ...section(7, [exports.length, ...exports.flat()]),
        ...section(10, [5, ...[4, 0, 0x41, 1, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b], ...[4, 0, 0x41, version, 0x0b], ...[2, 0, 0x0b]]),
    ]);
};

// What the node writes on the event socket (psibase/UiEvent.hpp), packed as it packs it.
const UiEventBody = record("UiEventBody", { service: u64, type: u64, data: field(bytes, { max: 2048 }) });
const Message = variant({
    EventsSubscribed: record("EventsSubscribed", { block: u32 }),
    EventsOfBlock: record("EventsOfBlock", { block: u32, sub: u32, events: list(nested(UiEventBody)) }),
    EventsReset: record("EventsReset", { block: u32 }),
    QueryResult: record("QueryResult", { sub: u32, block: u32, status: u16, body: bytes }),
    EventsGap: record("EventsGap", { sub: u32, oldest: u32 }),
});
/** psibase::eventKindBit(EventKind::ui): the kind is the top byte of an event's type. */
const UI = 1n << 56n;
export type Body = { service: bigint; type: bigint; data: Uint8Array };
/** `ipfs`' "this account's site changed" (packages/user/Ipfs/service/src/store.rs `site_changed`): the account, little-endian, and the 32 bytes of its new site folder; all zeros: it has none. */
export const filesSite = (account: string, folder = 7): Body => {
    const data = new Uint8Array(40);
    new DataView(data.buffer).setBigUint64(0, accountNumber(account), true);
    data.fill(folder, 8);
    return { service: accountNumber("ipfs"), type: UI | (1n << 1n), data };
};
/** `sites`' SiteFileChanged (packages/user/Sites/include/services/user/Sites.hpp), event bit 1. */
const SiteFileChanged = record("SiteFileChanged", { site: u64, path: utf8, contentHash: fixedBytes(32) });
export const sitesFile = (account: string, path: string, hash = 7): Body => ({
    service: accountNumber("sites"),
    type: UI | 1n,
    data: SiteFileChanged.encodeChecked({ site: accountNumber(account), path, contentHash: new Uint8Array(32).fill(hash) }) as Uint8Array,
});

type Fake = { sent: SocketRequest[]; closed: boolean; onopen: any; onmessage: any; onclose: any; onerror: any; binaryType: string; send(d: unknown): void; close(): void };

export const made = (user = "alice") => {
    // ------------------------------------------------------------ the node
    /** The file each app's site serves now: its version; "broken": bytes that are no module; absent: none. */
    const serves = new Map<string, number | "broken">();
    const node = { head: 10, serves, asked: [] as string[], fails: undefined as string | undefined, ignoresCondition: false, stamps304: 0 };
    const tagOf = (version: number | "broken") => `"file-${version}"`;
    const fileOf = (version: number | "broken") =>
        new Response((version === "broken" ? Uint8Array.of(1, 2, 3) : pluginFile(version)) as BodyInit, { headers: { ETag: tagOf(version), "Psibase-Block": String(node.head) } });
    const loadPlugin = async (app: string) => {
        node.asked.push(app);
        if (node.fails) throw new Error(node.fails);
        const version = serves.get(app);
        return version === undefined ? undefined : fileOf(version);
    };
    /** As deps.ts `pluginAgain`: `If-None-Match: tag`, `Psibase-At-Least-Block: atLeast`. A 304 carries no stamp (the node stamps none: handle_request.rs `stamp_block`). */
    const pluginAgain = async (app: string, tag: string | undefined, atLeast: number) => {
        node.asked.push(`${app} if not ${tag ?? "-"} at ${atLeast}`);
        if (node.fails) throw new Error(node.fails);
        const version = serves.get(app);
        if (version === undefined) return { file: "none" as const, block: node.head };
        if (tag === tagOf(version)) return { file: "same" as const, block: node.stamps304 };
        return { file: fileOf(version), block: node.head };
    };

    // ---------------------------------------------------------- the broker
    /** The version of the module that runs for each app, and every start there was. */
    const runs = new Map<string, number>();
    const starts: string[] = [];
    /** The requests a module was given and has not answered, each with the app it is to answer. */
    const waiting = new Map<number, string>();
    let request = 0;
    const outcome = (over: Partial<Outcome> = {}): Outcome => ({ error: null, request: 0, hostCalls: [], outside: [], log: [], nextDeadline: 0, ...over });
    const reply = (app: string, to: number, method: string, value: unknown): Outside => ({ to: `${app}/view`, from: app, inReplyTo: to, method, json: JSON.stringify(value) });
    const broker = {
        /** Set: `add_plugin` answers this error and starts nothing (a schema the broker cannot read). */
        refuses: undefined as string | undefined,
        cancelled: [] as number[],
        listen: () => undefined,
        addPlugin: (app: string, module: { schema(): Uint8Array }) => {
            if (broker.refuses) return outcome({ error: broker.refuses });
            // As rust/psibase_broker `Broker::add`: the instance that ran ends, and what it was to answer fails.
            const failed = [...waiting].filter(([, to]) => to === app).map(([asked]) => asked);
            failed.forEach((asked) => waiting.delete(asked));
            runs.set(app, module.schema().length);
            starts.push(`${app} v${module.schema().length}`);
            return outcome({ outside: failed.map((asked) => reply(app, asked, "error", "instance-ended: the module was started again")) });
        },
        /** "which": answered at once with the version that runs; "wait": not answered. */
        call: (app: string, method: string) => {
            const asked = ++request;
            if (method === "wait") return waiting.set(asked, app), outcome({ request: asked });
            return outcome({ request: asked, outside: [reply(app, asked, "ok", `v${runs.get(app)}`)] });
        },
        /** A live query: its first answer is the version that runs, and it stays open. */
        live: (app: string) => {
            const asked = ++request;
            waiting.set(asked, app);
            return outcome({ request: asked, outside: [{ ...reply(app, asked, "next", null), live: { block: 1, pending: false, followed: true, answer: Uint8Array.of(runs.get(app)!) } }] });
        },
        cancel: (_app: string, asked: number) => (waiting.delete(asked), broker.cancelled.push(asked), outcome()),
        hostReply: () => outcome(),
        tick: () => outcome(),
        /** The app's plugin emits an event to its pages. */
        emits: (app: string, name: string) => inner.process(outcome({ outside: [{ to: `${app}/view`, from: app, inReplyTo: null, method: name, json: "null" }] })),
    };

    // ------------------------------------------------------------ the host
    const connections: Fake[] = [];
    const logs: string[] = [];
    const host = new ClientHost({
        user,
        chain: "c0ffee",
        session: 1,
        token: () => (user ? "the-token" : undefined),
        subscribed: memorySubscribed([]),
        loadPlugin,
        pluginAgain,
        socket: {
            // (What is sent is kept as it was asked, and packed as ever.)
            codec: { ...socketCodec, pack: (asked: SocketRequest) => (connections.at(-1)!.sent.push(asked), socketCodec.pack(asked)) },
            accountNumber,
            connect: () => {
                const socket: Fake = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [], closed: false, send: () => undefined, close: () => void (socket.closed = true) };
                connections.push(socket);
                return socket;
            },
        },
        now: () => 0,
        setTimeout: () => 0,
        clearTimeout: () => undefined,
        log: (line: string) => void logs.push(line),
    } as unknown as HostDeps);
    const inner = host as unknown as { start(): Promise<void>; broker: unknown; hostCall(call: HostCall): void; process(outcome: Outcome): void };
    inner.start = async () => void (inner.broker = broker);

    /** A page of `app` (its channel, as the frame makes it for the app's own page). */
    const page = (app: string, over: Partial<Channel> = { page: true }) => {
        const said: Payload[] = [];
        const channel: Channel = { app, ...over, send: (payload) => void said.push(payload) };
        let calls = 0;
        const replies = () => said.flatMap((p) => (p.kind === "reply" ? [p.ok ? `${p.id} ok ${p.json}` : `${p.id} ${p.source} ${p.code ?? "-"} ${p.message}`] : []));
        return {
            channel,
            said,
            states: () => said.flatMap((p) => (p.kind === "state" ? [`${p.state.status}${p.state.reason ? `: ${p.state.reason}` : ""}`] : [])),
            replies,
            /** The page connects, and its app's plugin has answered it (or it was told why not). */
            connect: async () => {
                host.attach(channel);
                await until(() => said.some((p) => p.kind === "state" && p.state.status !== "starting"), `${app}'s page is told what came of its connect`);
            },
            /** The page calls its plugin, and has its reply. */
            call: async (method = "which") => {
                const id = ++calls;
                host.call(channel, id, method, "[]");
                await until(() => said.some((p) => p.kind === "reply" && p.id === id), `the reply to call ${id} of ${app}'s page`);
                return replies().at(-1)!;
            },
        };
    };

    // ---------------------------------------------------- the event socket
    const tell = (type: string, value: object) => {
        const packed = Message.encodeChecked({ type, value } as never) as Uint8Array;
        connections.at(-1)!.onmessage({ data: packed.buffer.slice(packed.byteOffset, packed.byteOffset + packed.byteLength) });
    };
    const socket = {
        /** A plugin follows the chain's head: the host opens its one connection, and the node says from which block on it is told. */
        open: (block = node.head, app = "shop") => {
            inner.hostCall({ id: 900 + connections.length, from: app, app, origin: app, root: 0, own: false, notification: false, confirm: false, method: "subscribe", json: JSON.stringify({ request: { content_type: "application/x-psibase-head", body: "" } }) });
            connections.at(-1)!.onopen({});
            tell("EventsSubscribed", { block });
        },
        subscribed: (block: number) => tell("EventsSubscribed", { block }),
        /** The events of `block` under the subscription `sub` (0: the host's own filters). */
        events: (block: number, bodies: Body[], sub = 0) => tell("EventsOfBlock", { block, sub, events: bodies }),
        reset: (block: number) => tell("EventsReset", { block }),
        gap: (sub: number) => tell("EventsGap", { sub, oldest: 1 }),
        drops: () => connections.at(-1)!.onclose({ code: 1006, reason: "" }),
    };

    return { host, inner, node, broker, runs, starts, page, socket, connections, logs };
};

describe("an app's client plugin was upgraded on the network while a host runs the one before (gofractally/psibase#2705)", () => {
    it("THE HOST HEARS THE NODE: the app's site changed, a page of the app connects, and it is answered by the new plugin", async () => {
        const h = made();
        h.node.serves.set("shop", 1);
        const open = h.page("shop");
        await open.connect();
        expect(await open.call()).toBe('1 ok "v1"');
        h.socket.open(10);

        // The app is upgraded in block 12, and the node says so to whoever listens.
        h.node.serves.set("shop", 2);
        h.node.head = 12;
        h.socket.events(12, [filesSite("shop")]);

        const next = h.page("shop");
        await next.connect();
        expect(await next.call()).toBe('1 ok "v2"');
        expect(h.starts).toEqual(["shop v1", "shop v2"]);
    });

    it("THE HOST HAS NO EVENT CONNECTION (no plugin of it subscribed): what it could not hear it does not assume, and the page that connects is answered by the new plugin", async () => {
        const h = made();
        h.node.serves.set("shop", 1);
        const open = h.page("shop");
        await open.connect();
        expect(await open.call()).toBe('1 ok "v1"');
        expect(h.connections).toHaveLength(0);

        h.node.serves.set("shop", 2);
        h.node.head = 12;

        const next = h.page("shop");
        await next.connect();
        expect(await next.call()).toBe('1 ok "v2"');
        expect(h.starts).toEqual(["shop v1", "shop v2"]);
    });
});
