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
import { type Channel, ClientHost, HELD_REASON, type HostDeps, type Payload, reloadWords, toHex } from "./host";
import { memorySubscribed } from "./subscribed";
import { tableWire } from "./table-wire";
import { channelOf } from "../test/named";

const { record, field, list, nested, variant, bytes, fixedBytes, utf8, u8, u16, u32, u64, i64 } = psio;

/** Until `check` holds: the turns in between are the host's own (a module is compiled off this thread). */
const until = async (check: () => boolean, what: string) => {
    const deadline = Date.now() + 5000;
    while (!check()) {
        if (Date.now() > deadline) throw new Error(`never: ${what}`);
        await new Promise((r) => setTimeout(r, 1));
    }
};
/** What is already on its way has happened: for what must NOT follow. */
const idle = async () => {
    for (let i = 0; i < 4; ++i) await new Promise((r) => setTimeout(r, 0));
};

/** A smallest client plugin (wasm-module.test.ts) whose schema is `version` bytes long: which file a module was made from can be read off it. It says contract 6. */
const pluginFile = (version: number): Uint8Array => {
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
        ...section(10, [5, ...[4, 0, 0x41, 6, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b], ...[4, 0, 0x41, version, 0x0b], ...[2, 0, 0x0b]]),
    ]);
};

// What the node writes on the event socket (psibase/UiEvent.hpp), packed as it packs it.
const UiEventBody = record("UiEventBody", { service: u64, type: u64, data: field(bytes, { max: 2048 }) });
const Message = variant({
    EventsSubscribed: record("EventsSubscribed", { block: u32 }),
    EventsOfBlock: record("EventsOfBlock", { block: u32, sub: u32, events: list(nested(UiEventBody)), time: u32 }),
    EventsReset: record("EventsReset", { block: u32 }),
    QueryResult: record("QueryResult", { sub: u32, block: u32, status: u16, body: bytes }),
    EventsGap: record("EventsGap", { sub: u32, oldest: u32 }),
});
/** psibase::eventKindBit(EventKind::ui): the kind is the top byte of an event's type. */
const UI = 1n << 56n;
type Body = { service: bigint; type: bigint; data: Uint8Array };
/** `ipfs`' "this account's site changed" (packages/user/Ipfs/service/src/store.rs `site_changed`): the account, little-endian, and the 32 bytes of its new site folder; all zeros: it has none. */
const filesSite = (account: string, folder = 7): Body => {
    const data = new Uint8Array(40);
    new DataView(data.buffer).setBigUint64(0, accountNumber(account), true);
    data.fill(folder, 8);
    return { service: accountNumber("ipfs"), type: UI | (1n << 1n), data };
};
/** The node's block event (psibase/UiEvent.hpp `BlockEvent`): the block is the published head. */
const BlockEvent = record("BlockEvent", { blockNum: u32, time: i64, producer: u64, commitNum: u32, blockId: fixedBytes(32), previous: fixedBytes(32) });
const headIs = (block: number): Body => ({
    service: accountNumber("transact"),
    type: UI | (1n << 55n),
    data: BlockEvent.encodeChecked({ blockNum: block, time: 0n, producer: 1n, commitNum: 0, blockId: new Uint8Array(32), previous: new Uint8Array(32) }) as Uint8Array,
});
/** `sites`' SiteFileChanged (packages/user/Sites/include/services/user/Sites.hpp), event bit 1. */
const SiteFileChanged = record("SiteFileChanged", { site: u64, path: utf8, contentHash: fixedBytes(32) });
const sitesFile = (account: string, path: string, hash = 7): Body => ({
    service: accountNumber("sites"),
    type: UI | 1n,
    data: SiteFileChanged.encodeChecked({ site: accountNumber(account), path, contentHash: new Uint8Array(32).fill(hash) }) as Uint8Array,
});
/**
 * `setcode`'s EntryChanged (packages/system/SetCode/service-rs/src/lib.rs), its UI event of index 1: the account's
 * entry of the kind `kind` (1: the one its pages and its plugin are served from) is `hash` from here on; all zeros:
 * it has none any more. A record that may gain members, made with psio's record (site-changed.test.ts holds what
 * that makes to the bytes the service makes).
 */
const EntryChanged = record("EntryChanged", { account: u64, kind: u8, hash: fixedBytes(32) });
const codeEntry = (account: string, kind = 1, hash = 7): Body => ({
    service: accountNumber("setcode"),
    type: UI | (1n << 1n),
    data: EntryChanged.encodeChecked({ account: accountNumber(account), kind, hash: new Uint8Array(32).fill(hash) }) as Uint8Array,
});

type Fake = { sent: SocketRequest[]; closed: boolean; onopen: any; onmessage: any; onclose: any; onerror: any; binaryType: string; send(d: unknown): void; close(): void };

const made = (user = "alice") => {
    // ------------------------------------------------------------ the node
    /** The file each app's site serves now: its version; "broken": bytes that are no module; absent: none. */
    const serves = new Map<string, number | "broken">();
    const node = { head: 10, serves, asked: [] as string[], fails: undefined as string | undefined };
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
        if (tag === tagOf(version)) return { file: "same" as const, block: 0 };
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
        /** (A call made on a channel of the dock's.) */
        callShown: (app: string, method: string) => broker.call(app, method),
        /** What was entered under a ticket (on the channel of a frame that shows one stored action): each call and each live query. */
        ticketed: [] as string[],
        callTicket: (app: string, method: string) => (broker.ticketed.push(`call ${method}`), broker.call(app, method)),
        liveTicket: (app: string) => (broker.ticketed.push("live"), broker.live(app)),
        /** A live query: its first answer is the version that runs, and it stays open. */
        live: (app: string) => {
            const asked = ++request;
            waiting.set(asked, app);
            return outcome({ request: asked, outside: [{ ...reply(app, asked, "next", null), live: { block: 1, pending: false, followed: true, answer: Uint8Array.of(runs.get(app)!) } }] });
        },
        cancel: (_app: string, asked: number) => (waiting.delete(asked), broker.cancelled.push(asked), outcome()),
        /** What the host answered a module's host call with. */
        answered: [] as string[],
        hostReply: (id: number, method: string, json: string) => (broker.answered.push(`${id} ${method} ${json}`), outcome()),
        /** (A table call is answered by its own way, packed: its failure's words are read here as the broker reads them.) */
        tableReply: (id: number, failed: boolean, body: Uint8Array) =>
            (broker.answered.push(`${id} table ${failed ? `error ${JSON.stringify(tableWire.words.decode(body))}` : `ok ${toHex(body)}`}`), outcome()),
        loaded: [] as string[],
        pluginLoaded: (app: string, added: boolean) => (broker.loaded.push(`${app} ${added}`), outcome()),
        tick: () => outcome(),
        /** The app's plugin emits an event to its pages. */
        emits: (app: string, name: string) => inner.process(outcome({ outside: [{ to: `${app}/view`, from: app, inReplyTo: null, method: name, json: "null" }] })),
    };

    // ------------------------------------------------------------ the host
    const connections: Fake[] = [];
    const logs: string[] = [];
    const timers: { run: () => void; ms: number }[] = [];
    /** The host's clock, which a test moves (nothing runs because it moved: the timers are kept, not run). */
    const clock = { now: 0 };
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
        now: () => clock.now,
        setTimeout: (run: () => void, ms: number) => timers.push({ run, ms }),
        clearTimeout: () => undefined,
        log: (line: string) => void logs.push(line),
    } as unknown as HostDeps);
    const inner = host as unknown as { start(): Promise<void>; broker: unknown; hostCall(call: HostCall): void; process(outcome: Outcome): void };
    // (The broker is this test's: nothing is fetched or compiled for it.)
    inner.broker = broker;
    inner.start = async () => undefined;

    /** EVERY PAYLOAD THAT IS SENT ON ANY CHANNEL, in order: the channel's app and the payload's kind. */
    const told: string[] = [];
    /** A page of `app` (its channel, as the frame makes it for the app's own page). */
    const page = (app: string, over: Partial<Channel> = { page: true }) => {
        const said: Payload[] = [];
        const channel: Channel = channelOf({ app, ...over, send: (payload) => void (said.push(payload), told.push(`${app}: ${payload.kind}`)) });
        let calls = 0;
        const replies = () => said.flatMap((p) => (p.kind === "reply" ? [p.ok ? `${p.id} ok ${p.json}` : `${p.id} ${p.source} ${p.code ?? "-"} ${p.message}`] : []));
        return {
            channel,
            said,
            states: () => said.flatMap((p) => (p.kind === "state" ? [`${p.state.status}${p.state.reason ? `: ${p.state.reason}` : ""}`] : [])),
            replies,
            events: () => said.flatMap((p) => (p.kind === "event" ? [p.name] : [])),
            /** The requests the app's plugin asked this page to show. */
            presents: () => said.flatMap((p) => (p.kind === "present" ? [p.request] : [])),
            /** What the page's live queries were told: each answer (the version that gave it) and each end. */
            lives: () => said.flatMap((p) => (p.kind === "live" ? [`${p.id} v${p.answer[0]}`] : p.kind === "live-end" ? [`${p.id} ended: ${p.message ?? ""}`] : [])),
            live: (id: number) => host.live(channel, id, Uint8Array.of(1)),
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
            inner.hostCall({ id: 900 + connections.length, from: app, app, origin: app, root: 0, own: false, notification: false, method: "subscribe", json: JSON.stringify({ request: { content_type: "application/x-psibase-head", body: "" } }) });
            connections.at(-1)!.onopen({});
            tell("EventsSubscribed", { block });
        },
        subscribed: (block: number) => tell("EventsSubscribed", { block }),
        /** The node published `block`: the head a request is answered from. */
        head: (block: number) => tell("EventsOfBlock", { block, sub: 0, events: [headIs(block)], time: 0 }),
        answer: (sub: number, block: number) => tell("QueryResult", { sub, block, status: 200, body: new TextEncoder().encode("{}") }),
        /** The service refused the query of `sub`: a status that is not 200. */
        refuses: (sub: number, block: number) => tell("QueryResult", { sub, block, status: 403, body: new TextEncoder().encode("permission denied") }),
        /** The events of `block` under the subscription `sub` (0: the host's own filters). */
        events: (block: number, bodies: Body[], sub = 0) => tell("EventsOfBlock", { block, sub, events: bodies, time: 0 }),
        reset: (block: number) => tell("EventsReset", { block }),
        gap: (sub: number) => tell("EventsGap", { sub, oldest: 1 }),
        drops: () => connections.at(-1)!.onclose({ code: 1006, reason: "" }),
    };

    /** A module makes a host call (as the broker hands it out). */
    const hostCall = (app: string, id: number, method: string, args: unknown, from = app) =>
        inner.hostCall({ id, from, app, origin: app, root: 0, own: false, notification: from === "host", method, json: JSON.stringify(args) });
    /** `app`'s plugin reads a row of its tables (as the broker hands a table call out: one packed record and no JSON). */
    const reads = (app: string, id: number) =>
        inner.hostCall({ id, from: app, app, origin: app, root: 0, own: false, notification: false, method: "table_get", json: "", packed: tableWire.get.encode({ table: "t", key: Uint8Array.of(0x6b) }) });
    /** `app`'s plugin subscribes to its own service with a query: the host's subscription number is the count of those made. */
    const subscribes = (app: string, id: number) => hostCall(app, id, "subscribe", { request: { content_type: "application/graphql", body: toHex(new TextEncoder().encode("{ q }")) } });
    /** A TURN OF `app`'s PLUGIN in which it lets go of the stream of its call `id` (the broker's word for it): one outcome, as the broker hands it over. */
    const letsGo = (app: string, id: number) =>
        inner.process(outcome({ hostCalls: [{ id, from: app, app, origin: app, root: 0, own: false, notification: true, method: "cancelled", json: "{}" }] }));
    /** What was sent on the connection now, each request as it was asked. */
    const sent = () => connections.at(-1)!.sent;
    return { host, inner, node, broker, runs, starts, page, told, socket, connections, logs, timers, clock, hostCall, reads, subscribes, letsGo, sent };
};

/** The app's page is open and answered by version 1; the host hears the node from block 10 on. */
const running = async (app = "shop", hears = true) => {
    const h = made();
    h.node.serves.set(app, 1);
    const open = h.page(app);
    await open.connect();
    if (hears) h.socket.open(10, app);
    // (What is looked at from here on is what follows.)
    h.node.asked.length = 0;
    open.said.length = 0;
    h.told.length = 0;
    return { h, open };
};
/** The app is upgraded on the network in `block` (`version` null: its site is removed), and the node tells whoever listens. */
const upgraded = (h: ReturnType<typeof made>, app: string, block: number, version: number | "broken" | null = 2) => {
    if (version === null) h.node.serves.delete(app);
    else h.node.serves.set(app, version);
    h.node.head = block;
    h.socket.events(block, [filesSite(app, version === null ? 0 : 7)]);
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

describe("the node tells of a changed site: the host notes it, sends nothing on any channel, and fetches nothing", () => {
    it("AN APP THIS HOST DOES NOT RUN: nothing is asked of the node, no page is told anything, and nothing is kept of it (anybody can make every host hear one by writing to their own site)", async () => {
        const { h, open } = await running();
        const before = open.said.length;
        for (let block = 11; block < 40; ++block) h.socket.events(block, [filesSite("mallory"), sitesFile("mallory", "/client/client-plugin.wasm"), sitesFile("eve", "")]);
        await idle();
        expect(h.node.asked).toEqual([]);
        expect(open.said.length).toBe(before);
        expect((h.host as unknown as { changed: Map<string, number> }).changed.size).toBe(0);
        // And a page of the app that IS run, connecting after all that, has nothing asked for it either.
        const next = h.page("shop");
        await next.connect();
        expect(h.node.asked).toEqual([]);
        expect(await next.call()).toBe('1 ok "v1"');
    });

    it("THE APP IT RUNS: nothing is fetched and nothing restarted for the event itself, and NOTHING IS SENT ON ANY CHANNEL: not to the app's open pages, not to a page of another app", async () => {
        const { h, open } = await running();
        h.node.serves.set("tokens", 1);
        // (A second page of the app, and a page of another app.)
        await h.page("shop").connect();
        await h.page("tokens").connect();
        h.node.asked.length = 0;
        h.told.length = 0;
        upgraded(h, "shop", 12);
        // A second change, while the file is still the one from before the first.
        upgraded(h, "shop", 13, 3);
        await idle();
        expect(h.told).toEqual([]);
        expect(h.node.asked).toEqual([]);
        expect(h.starts).toEqual(["shop v1", "tokens v1"]);
        // The page goes on being answered by what runs: the event replaced nothing.
        expect(await open.call()).toBe('1 ok "v1"');
    });

    it("A CHANGE THAT COMES AFTER the app's file was asked for again and found the same: nothing is sent for it either, and the app is marked again (the next page asks at that block)", async () => {
        const { h } = await running();
        h.socket.events(12, [filesSite("shop")]);
        h.socket.head(12);
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12']);
        h.told.length = 0;
        h.socket.events(14, [filesSite("shop")]);
        expect(h.told).toEqual([]);
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12', 'shop if not "file-1" at 14']);
    });

    it("A CHANGE TOLD FOR AN OLDER BLOCK after one of a newer block does not move the mark back: the next page asks at the newer block", async () => {
        const { h } = await running();
        // (Nothing on the way puts what the node tells in order: each event comes with the block its message names.)
        h.socket.events(14, [filesSite("shop")]);
        h.socket.events(12, [filesSite("shop")]);
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 14']);
    });

    it("`sites` tells of ONE FILE: the plugin's path marks the app, an EMPTY path (some file, whose path did not fit) marks it, and any other file of the site does not", async () => {
        for (const [path, asks] of [["/client/client-plugin.wasm", true], ["", true], ["/index.html", false], ["/client/client-plugin.wasm.map", false]] as const) {
            const { h } = await running("profiles");
            h.node.serves.set("profiles", 2);
            h.node.head = 12;
            h.socket.events(12, [sitesFile("profiles", path)]);
            expect(h.told, path).toEqual([]);
            const next = h.page("profiles");
            await next.connect();
            expect(h.node.asked, path).toEqual(asks ? ['profiles if not "file-1" at 12'] : []);
            expect(await next.call(), path).toBe(asks ? '1 ok "v2"' : '1 ok "v1"');
        }
    });

    it("an event that is neither (another event of the same services, another service's) marks nothing", async () => {
        const { h } = await running();
        const files = filesSite("shop");
        const site = sitesFile("shop", "");
        h.socket.events(12, [
            // `ipfs`' "this account's files changed" (index 0), `sites`' bit 2, and the right bits from a service that is neither.
            { ...files, type: (1n << 56n) | 1n },
            { ...site, type: (1n << 56n) | 2n },
            { ...files, service: accountNumber("mallory") },
            { ...site, service: accountNumber("mallory") },
            // Bytes that are no such event's data.
            { ...files, data: Uint8Array.of(1, 2, 3) },
            { ...site, data: Uint8Array.of(1, 2, 3) },
        ]);
        expect(h.told).toEqual([]);
        await h.page("shop").connect();
        expect(h.node.asked).toEqual([]);
    });

    it("THE FILES APP IS OPEN and its plugin follows `ipfs`: its subscription is the socket's ONE filter for `ipfs` (the node keeps one for a service), so another app's changed site is told under ITS number: the host hears it all the same, and the Files plugin is told of it too", async () => {
        const { h } = await running();
        h.node.serves.set("ipfs", 1);
        await h.page("ipfs").connect();
        h.subscribes("ipfs", 41);
        await until(() => h.sent().some((r) => r.query), "the Files plugin's subscription is on the socket");
        const sub = h.sent().find((r) => r.query)!.query!.sub;
        h.socket.answer(sub, 11);
        h.node.asked.length = 0;
        const answered = h.broker.answered.length;
        // shop is upgraded in block 12; the node tells of it under the number of the subscription that is its filter for `ipfs` now.
        h.node.serves.set("shop", 2);
        h.node.head = 12;
        h.socket.events(12, [filesSite("shop")], sub);
        const next = h.page("shop");
        await next.connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12']);
        expect(await next.call()).toBe('1 ok "v2"');
        // The Files plugin was told of the event of block 12, as its subscription asked.
        const said = h.broker.answered.slice(answered).filter((line) => line.startsWith("41 next "));
        expect(said.map((line) => JSON.parse(line.slice("41 next ".length)).block)).toEqual([12]);
    });

    it("A GUEST'S HOST asks the node for no such events (the node tells a guest of blocks only, and closes the socket of one that asks more); a user's asks for these three and no other", async () => {
        const guest = made("");
        guest.socket.open(10);
        expect(guest.sent()[0].subscribe).toEqual([{ service: accountNumber("transact"), mask: 1n << 55n, kinds: 1 }]);
        const user = made();
        user.socket.open(10);
        expect(user.sent()[0].subscribe).toEqual([
            { service: accountNumber("transact"), mask: 1n << 55n, kinds: 1 },
            { service: accountNumber("ipfs"), mask: 2n, kinds: 1 },
            { service: accountNumber("sites"), mask: 1n, kinds: 1 },
            { service: accountNumber("setcode"), mask: 2n, kinds: 1 },
        ]);
    });
});

describe("`setcode` tells that an account's entry changed: what its address answers may be another, whether or not a store was told to follow (gofractally/psibase#3446)", () => {
    it("THE APP IT RUNS, a lone change of its entry of the pages' kind (nothing followed: its address answers `not there` now): the block is noted, NOTHING IS SENT ON ANY CHANNEL and nothing is asked of the node for the event; then a page of the app connects, its file is asked for conditionally at the event's block, and `not there` is the end of the plugin that ran", async () => {
        const { h, open } = await running();
        h.node.serves.delete("shop");
        h.node.head = 12;
        h.socket.events(12, [codeEntry("shop")]);
        await idle();
        expect(h.told).toEqual([]);
        expect(h.node.asked).toEqual([]);
        expect(h.starts).toEqual(["shop v1"]);
        // The page that was open goes on being answered by what runs: the event replaced nothing.
        expect(await open.call()).toBe('1 ok "v1"');
        const next = h.page("shop");
        await next.connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12']);
        expect(next.states()).toEqual(["starting", "stale: shop has no client plugin"]);
        expect(open.states().at(-1)).toBe("stale: shop was updated on the network: reload this page");
    });

    it("THE ENTRY IS SET BACK, a lone change again (to the folder the store still has published: the address answers again): nothing is sent for the event, not to the page that was told `no client plugin` either, and the page that connects has the file asked for plainly at that block and is answered by the plugin", async () => {
        const { h } = await running();
        h.node.serves.delete("shop");
        h.node.head = 12;
        h.socket.events(12, [codeEntry("shop", 1, 0)]);
        const none = h.page("shop");
        await none.connect();
        expect(none.states()).toEqual(["starting", "stale: shop has no client plugin"]);
        h.node.asked.length = 0;
        h.told.length = 0;
        h.node.serves.set("shop", 1);
        h.node.head = 14;
        h.socket.events(14, [codeEntry("shop")]);
        expect(h.told).toEqual([]);
        const next = h.page("shop");
        await next.connect();
        expect(h.node.asked).toEqual(["shop if not - at 14"]);
        expect(await next.call()).toBe('1 ok "v1"');
        expect(h.starts).toEqual(["shop v1", "shop v1"]);
    });

    it("AN APP THIS HOST DOES NOT RUN: nothing is asked of the node, no page is told anything, and nothing is kept of it (anybody can make every host hear one by changing their own entry)", async () => {
        const { h, open } = await running();
        const before = open.said.length;
        for (let block = 11; block < 40; ++block) h.socket.events(block, [codeEntry("mallory"), codeEntry("eve", 1, 0)]);
        await idle();
        expect(h.node.asked).toEqual([]);
        expect(open.said.length).toBe(before);
        expect((h.host as unknown as { changed: Map<string, number> }).changed.size).toBe(0);
        await h.page("shop").connect();
        expect(h.node.asked).toEqual([]);
    });

    it("an entry of ANOTHER KIND of the app it runs (2, 255), `setcode`'s other event (a change of code, index 0) and another service's event of that bit mark nothing", async () => {
        const { h } = await running();
        const entry = codeEntry("shop");
        h.socket.events(12, [codeEntry("shop", 2), codeEntry("shop", 255), { ...entry, type: UI | 1n }, { ...entry, service: accountNumber("mallory") }, { ...entry, data: Uint8Array.of(1, 2, 3) }]);
        expect(h.told).toEqual([]);
        await h.page("shop").connect();
        expect(h.node.asked).toEqual([]);
    });

    it("A PUBLISH THAT IS FOLLOWED tells twice in one block (`setcode` at the entry, `ipfs` at the follow): one note, nothing sent on any channel, and ONE asking when a page connects", async () => {
        const { h } = await running();
        h.node.serves.set("shop", 2);
        h.node.head = 12;
        h.socket.events(12, [codeEntry("shop"), filesSite("shop")]);
        expect(h.told).toEqual([]);
        const next = h.page("shop");
        await next.connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12']);
        expect(await next.call()).toBe('1 ok "v2"');
        expect(h.starts).toEqual(["shop v1", "shop v2"]);
    });

    it("a lone change, and another in a LATER block while the file is still of before the first: each block is noted (the file is asked for at the later one) and nothing is sent on any channel", async () => {
        const { h } = await running();
        h.socket.events(12, [codeEntry("shop")]);
        h.socket.events(14, [codeEntry("shop", 1, 0)]);
        expect(h.told).toEqual([]);
        expect((h.host as unknown as { changed: Map<string, number> }).changed.get("shop")).toBe(14);
        h.node.head = 14;
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 14']);
    });

    it("A CHANGE OF THE ENTRY TOLD FOR AN OLDER BLOCK after one of a newer block does not move the mark back: the next page asks at the newer block", async () => {
        const { h } = await running();
        // (As for a site's change: each event comes with the block its message names, in whatever order the node tells them.)
        h.socket.events(14, [codeEntry("shop")]);
        h.socket.events(12, [codeEntry("shop", 1, 0)]);
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 14']);
    });
});

describe("a page of a marked app connects: the file is asked for again, conditionally, and the answer decides", () => {
    it("THE SAME FILE: nothing is restarted and nothing a plugin or a page holds is touched; the mark is cleared (the next page asks nothing)", async () => {
        const { h, open } = await running();
        open.live(1);
        h.subscribes("shop", 41);
        await until(() => h.sent().some((r) => r.query), "the plugin's subscription is on the socket");
        const requests = h.sent().length;
        // The site changed in block 12 (another file of it), and the node has published that block.
        h.node.head = 12;
        h.socket.events(12, [filesSite("shop")]);
        h.socket.head(12);
        const next = h.page("shop");
        await next.connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12']);
        expect(h.starts).toEqual(["shop v1"]);
        expect(await next.call()).toBe('1 ok "v1"');
        // The page that was open: answered as before, its live query open, told of no other state.
        expect(open.states()).toEqual([]);
        expect(open.lives()).toEqual(["1 v1"]);
        expect(await open.call()).toBe('1 ok "v1"');
        expect(h.broker.cancelled).toEqual([]);
        // The plugin's subscription is still the node's: nothing was unsubscribed.
        expect(h.sent().length).toBe(requests);
        // Cleared: another page connects and nothing is asked.
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12']);
    });

    it("ANOTHER FILE: it is started once, in the place of the one that ran; the request names the content id it started from and the event's block", async () => {
        const { h } = await running();
        upgraded(h, "shop", 12);
        const next = h.page("shop");
        await next.connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12']);
        expect(h.starts).toEqual(["shop v1", "shop v2"]);
        expect(next.states()).toEqual(["starting", "live"]);
        // What runs now is of the event's block: a page that connects after asks nothing.
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12']);
        expect(h.starts).toEqual(["shop v1", "shop v2"]);
    });

    it("TWO PAGES THAT CONNECT AT ONCE: asked once, started once, and both are answered by the new plugin (neither is told to load again)", async () => {
        const { h } = await running();
        upgraded(h, "shop", 12);
        const one = h.page("shop");
        const two = h.page("shop");
        h.host.attach(one.channel);
        h.host.attach(two.channel);
        await until(() => [one, two].every((p) => p.states().at(-1) === "live"), "both pages are live");
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12']);
        expect(h.starts).toEqual(["shop v1", "shop v2"]);
        expect(await one.call()).toBe('1 ok "v2"');
        expect(await two.call()).toBe('1 ok "v2"');
        expect(one.states()).toEqual(["starting", "live"]);
        expect(two.states()).toEqual(["starting", "live"]);
    });

    it("TWO PAGES THAT CONNECT AT ONCE share ONE asking even where its answer settles nothing (a `same` asked for before the node was seen at the event's block): the node is asked once for the two, not once each", async () => {
        const { h } = await running();
        // The site changed in block 12, which the node has not published yet: the host has seen it at 10.
        h.socket.events(12, [filesSite("shop")]);
        const one = h.page("shop");
        const two = h.page("shop");
        h.host.attach(one.channel);
        h.host.attach(two.channel);
        await until(() => [one, two].every((p) => p.states().at(-1) === "live"), "both pages are live");
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12']);
        expect(await two.call()).toBe('1 ok "v1"');
        // (Not settled: the page that connects next asks, as after one page's connect.)
        await h.page("shop").connect();
        expect(h.node.asked.length).toBe(2);
    });

    it("THE PAGE THAT CONNECTS is answered by NOTHING until the node has said: its call waits for the answer, and is answered by the new plugin", async () => {
        const { h } = await running();
        upgraded(h, "shop", 12);
        const next = h.page("shop");
        h.host.attach(next.channel);
        // (Called in the same turn as the connect: the plugin that runs then is the old one.)
        expect(await next.call()).toBe('1 ok "v2"');
    });

    it("EVERY OTHER PAGE OF THE APP that was open is told, once, to load again, and is refused from then on in those words: its calls, its live queries, the plugin's events", async () => {
        const { h, open } = await running();
        open.live(1);
        upgraded(h, "shop", 12);
        const next = h.page("shop");
        await next.connect();
        const words = "shop was updated on the network: reload this page";
        expect(reloadWords("shop")).toBe(words);
        expect(open.states()).toEqual([`stale: ${words}`]);
        // What it had open at the instance that ended: answered by the broker, in its words.
        expect(open.lives()).toEqual(["1 v1", "1 ended: instance-ended: the module was started again"]);
        // What it asks from here on is NOT answered by a plugin it was not built for.
        expect(await open.call()).toBe(`1 host unavailable ${words}`);
        open.live(2);
        await until(() => open.lives().length === 3, "the page's second live query is answered");
        expect(open.lives().at(-1)).toBe(`2 ended: ${words}`);
        h.broker.emits("shop", "changed");
        expect(open.events()).toEqual([]);
        expect(next.events()).toEqual(["changed"]);
        // Nor is it asked to show a request of the plugin that runs now.
        h.hostCall("shop", 60, "present", { app: "shop", route: "/approve", request: "r1", asker: "shop", origin: "shop" });
        expect(open.presents()).toEqual([]);
        expect(next.presents()).toEqual(["r1"]);
        // The socket's state is not told to it as if it were served (it would read as live again).
        h.socket.drops();
        expect(open.states().at(-1)).toBe(`stale: ${words}`);
        expect(next.states().at(-1)).toMatch(/^stale: lost: /);
    });

    it("A SUBSCRIPTION OF THE NEW PLUGIN'S THAT IS HELD is said to the page it answers, and NOT to a page that was told to load again (it would read as served again); nor is it told `live` when the hold is over", async () => {
        const { h, open } = await running();
        upgraded(h, "shop", 12);
        const next = h.page("shop");
        await next.connect();
        const words = reloadWords("shop");
        expect(open.states()).toEqual([`stale: ${words}`]);
        const queries = () => h.sent().flatMap((r) => (r.query ? [r.query.sub] : []));
        const before = queries().length;
        h.subscribes("shop", 41);
        await until(() => queries().length === before + 1, "the new plugin's subscription is on the socket");
        // The service refuses it; the plugin subscribes again at once: that one is held, and the host says so to the app's pages.
        h.socket.refuses(queries().at(-1)!, 13);
        h.subscribes("shop", 42);
        await idle();
        expect(next.states().at(-1)).toBe(`not live: ${HELD_REASON}`);
        expect(open.states()).toEqual([`stale: ${words}`]);
        // The plugin lets go of the one that is held: nothing of the app is held any more, and the page it answers is told so.
        h.letsGo("shop", 42);
        expect(next.states().at(-1)).toBe("live");
        expect(open.states()).toEqual([`stale: ${words}`]);
    });

    it("AN EVENT WHOSE ACCOUNT NAMES ARE STILL BEING LOOKED UP when the page is set apart is not sent to it once the names are there", async () => {
        const { h, open } = await running();
        // The names in an event's body are looked up (pql.ts `displayAccounts`), and here the answer waits.
        let named!: (json: string) => void;
        const deps = (h.host as unknown as { deps: { pql?: unknown } }).deps;
        deps.pql = { compile: () => undefined, forget: () => undefined, resetNames: () => undefined, displayAccounts: () => new Promise<string>((resolve) => (named = resolve)) };
        h.broker.emits("shop", "changed");
        expect(open.events()).toEqual([]);
        // Meanwhile the app is upgraded and another page of it connects: the first page is set apart.
        upgraded(h, "shop", 12);
        const next = h.page("shop");
        await next.connect();
        expect(open.states().at(-1)).toBe("stale: shop was updated on the network: reload this page");
        // The names arrive: the event is of the plugin that ended, and the page set apart is sent nothing of it.
        named("null");
        await idle();
        expect(open.events()).toEqual([]);
        // (The page that connected afterwards was not open when the event was emitted.)
        expect(next.events()).toEqual([]);
    });

    it("A CALL UNDER WAY at the plugin that is replaced is answered: the instance ended (the broker's word), and the page is told to load again", async () => {
        const { h, open } = await running();
        h.host.call(open.channel, 7, "wait", "[]");
        await idle();
        expect(open.replies()).toEqual([]);
        upgraded(h, "shop", 12);
        await h.page("shop").connect();
        expect(open.replies()).toEqual(["7 plugin - instance-ended: the module was started again"]);
        expect(open.states().at(-1)).toBe("stale: shop was updated on the network: reload this page");
    });

    it("THE DOCK'S OWN CHANNEL to the app's plugin is no page of the app (the dock's code is not the app's): it is not told to load again, and goes on with the plugin that runs", async () => {
        const h = made();
        h.node.serves.set("shop", 1);
        const dock = h.page("shop", { shell: "home" });
        await dock.connect();
        h.socket.open(10);
        dock.said.length = 0;
        h.told.length = 0;
        upgraded(h, "shop", 12);
        // (The change itself sends nothing, on this channel as on every other.)
        expect(h.told).toEqual([]);
        await h.page("shop", { shell: "home", page: true }).connect();
        expect(dock.states()).toEqual([]);
        expect(await dock.call()).toBe('1 ok "v2"');
    });

    it("A CHANNEL THAT SHOWS ONE STORED ACTION OF THE APP is a document of the app's own site, loaded for the plugin before: it is told, once, to load again as a page is, and its calls and live queries are refused from then on in those words and reach no plugin; the dock's own channel beside it is told nothing", async () => {
        const { h } = await running();
        const shows = h.page("shop", { shell: "home", ticket: 7n, session: 1 });
        const dock = h.page("shop", { shell: "home" });
        await shows.connect();
        await dock.connect();
        // (Answered under its ticket by the plugin it was loaded for.)
        await shows.call();
        shows.said.length = 0;
        dock.said.length = 0;
        upgraded(h, "shop", 12);
        await h.page("shop").connect();
        const words = reloadWords("shop");
        expect(shows.states()).toEqual([`stale: ${words}`]);
        expect(await shows.call()).toBe(`2 host unavailable ${words}`);
        shows.live(1);
        await until(() => shows.lives().length === 1, "the live query of the channel that shows is answered");
        expect(shows.lives()).toEqual([`1 ended: ${words}`]);
        // Nothing was entered under its ticket after the plugin was replaced: the one call before is all.
        expect(h.broker.ticketed).toEqual(["call which"]);
        // THE DOCK'S OWN CHANNEL to the same plugin is the dock's code: told nothing, and it goes on with the plugin that runs.
        expect([dock.states(), await dock.call()]).toEqual([[], '1 ok "v2"']);
        // The socket's word is not told to it as if it were served: the one state is all it was sent.
        h.socket.drops();
        expect(shows.states()).toEqual([`stale: ${words}`]);
    });

    it("A CHANNEL THAT SHOWS, CONNECTING WHILE THE FILE IS BEING ASKED FOR AGAIN for a page of its app, waits with that page (its document is as new as the page's): it is told nothing but `starting` until the node has answered, is told it is live once, when the new plugin runs, and is not told to load again", async () => {
        const { h } = await running();
        // The node's answer waits until the channel that shows has connected.
        const deps = (h.host as unknown as { deps: HostDeps }).deps;
        const again = deps.pluginAgain;
        let answers!: () => void;
        const waited = new Promise<void>((resolve) => (answers = resolve));
        deps.pluginAgain = async (...asked) => (await waited, again(...asked));
        upgraded(h, "shop", 12);
        const next = h.page("shop");
        h.host.attach(next.channel);
        const shows = h.page("shop", { shell: "home", ticket: 7n, session: 1 });
        h.host.attach(shows.channel);
        await idle();
        expect([shows.states(), next.states(), h.starts]).toEqual([["starting"], ["starting"], ["shop v1"]]);
        answers();
        await until(() => next.states().at(-1) === "live", "the page that connected is live");
        await idle();
        expect([h.node.asked, h.starts, shows.states(), await shows.call()]).toEqual([['shop if not "file-1" at 12'], ["shop v1", "shop v2"], ["starting", "live"], '1 ok "v2"']);
    });

    it("TWO CHANNELS THAT SHOW, of one app, connect at once after its file changed, and no document of the app's own site is attached beside them (only the dock's own channel, which started the plugin): the file is asked for once, and both are answered by the new plugin", async () => {
        const h = made();
        h.node.serves.set("shop", 1);
        const dock = h.page("shop", { shell: "home" });
        await dock.connect();
        h.socket.open(10);
        h.node.asked.length = 0;
        upgraded(h, "shop", 12);
        const first = h.page("shop", { shell: "home", ticket: 7n, session: 1 });
        const second = h.page("shop", { shell: "home", ticket: 8n, session: 1 });
        h.host.attach(first.channel);
        h.host.attach(second.channel);
        await until(() => first.states().at(-1) === "live", "the first is live");
        await idle();
        expect([h.node.asked, h.starts, first.states(), second.states(), await first.call(), await second.call()]).toEqual([
            ['shop if not "file-1" at 12'],
            ["shop v1", "shop v2"],
            ["starting", "live"],
            ["starting", "live"],
            '1 ok "v2"',
            '1 ok "v2"',
        ]);
    });

    it("A CHANNEL THAT SHOWS, whose own connect asked for the file, and THE NEW FILE DOES NOT START: it is told why and is answered by neither plugin, as a page that connected is; so is a second such channel that connected with it and waited for the same answer; the plugin that ran keeps running", async () => {
        const h = made();
        h.node.serves.set("shop", 1);
        const dock = h.page("shop", { shell: "home" });
        await dock.connect();
        h.socket.open(10);
        upgraded(h, "shop", 12);
        h.broker.refuses = "the schema of shop cannot be read";
        const first = h.page("shop", { shell: "home", ticket: 7n, session: 1 });
        const second = h.page("shop", { shell: "home", ticket: 8n, session: 1 });
        h.host.attach(first.channel);
        h.host.attach(second.channel);
        await until(() => first.states().length > 1, "the first is told what came of its connect");
        await idle();
        const words = "shop was updated on the network, and its new client plugin does not start: the schema of shop cannot be read";
        // The one whose own connect asked.
        expect([h.starts, first.states(), await first.call()]).toEqual([["shop v1"], ["starting", `stale: ${words}`], `1 host unavailable ${words}`]);
        // The one that connected with it.
        expect([second.states(), await second.call()]).toEqual([["starting", `stale: ${words}`], `1 host unavailable ${words}`]);
        // The dock's own channel goes on with the plugin that ran.
        expect([dock.states().at(-1), await dock.call()]).toEqual(["live", '1 ok "v1"']);
    });

    it("WHAT THE HOST HELD FOR THE INSTANCE THAT ENDED is dropped: its subscriptions (the node is told), the count of its failures, and that its last compiled answer could not be read", async () => {
        const { h } = await running();
        h.subscribes("shop", 41);
        await until(() => h.sent().some((r) => r.query), "the plugin's subscription is on the socket");
        const sub = h.sent().find((r) => r.query)!.query!.sub;
        h.socket.answer(sub, 10);
        const inner = h.host as unknown as { subs: Map<number, { app: string }>; failedSubs: Map<string, unknown>; failedReads: Map<string, unknown>; unread: Set<string> };
        inner.failedSubs.set("shop", { count: 6, at: 0 });
        inner.failedReads.set("shop", { count: 6, at: 0 });
        inner.unread.add("shop");
        expect([...inner.subs.values()].map((s) => s.app)).toEqual(["shop", "shop"]);
        const answered = h.broker.answered.length;
        upgraded(h, "shop", 12);
        await h.page("shop").connect();
        expect([...inner.subs.values()]).toEqual([]);
        expect(h.sent().at(-1)).toEqual({ unsubscribe: [accountNumber("shop")] });
        expect(inner.failedSubs.has("shop")).toBe(false);
        expect(inner.failedReads.has("shop")).toBe(false);
        expect(inner.unread.has("shop")).toBe(false);
        // Nothing more is said to a call of the instance that is gone: not the head that moves on either.
        h.socket.head(13);
        expect(h.broker.answered.length).toBe(answered);
    });

    it("A SUBSCRIPTION OF THE INSTANCE THAT ENDED WHICH WAS HELD (one of its came to nothing before) is dropped with it: the app's next moment asks the node for nothing of it, and nothing is answered to its call", async () => {
        const { h } = await running();
        const queries = () => h.sent().flatMap((r) => (r.query ? [r.query.sub] : []));
        h.subscribes("shop", 41);
        await until(() => queries().length === 1, "the plugin's subscription is on the socket");
        // The service refuses it; the plugin, which keeps its subscription up, subscribes again at once: that one is held.
        h.socket.refuses(queries()[0], 10);
        h.subscribes("shop", 42);
        await idle();
        expect(queries().length).toBe(1);
        const answered = h.broker.answered.length;
        // The app is upgraded, and a page of it connects: the instance that made call 42 is over.
        upgraded(h, "shop", 12);
        const next = h.page("shop");
        await next.connect();
        // A MOMENT OF THE APP, with the new instance running: its page calls its plugin.
        expect(await next.call()).toBe('1 ok "v2"');
        await idle();
        expect(queries().length).toBe(1);
        expect(h.broker.answered.length).toBe(answered);
    });

    it("WHAT THE APP'S PAGE WAS TOLD OF THAT HELD SUBSCRIPTION (`not live`) IS OVER WITH THE INSTANCE: the page that was open is told to load again and nothing after it, and the page that connects is told ONCE that it is live", async () => {
        const { h, open } = await running();
        const queries = () => h.sent().flatMap((r) => (r.query ? [r.query.sub] : []));
        h.subscribes("shop", 41);
        await until(() => queries().length === 1, "the plugin's subscription is on the socket");
        h.socket.refuses(queries()[0], 10);
        h.subscribes("shop", 42);
        await idle();
        expect(open.states()).toEqual([`not live: ${HELD_REASON}`]);
        upgraded(h, "shop", 12);
        const next = h.page("shop");
        await next.connect();
        await idle();
        expect(open.states()).toEqual([`not live: ${HELD_REASON}`, `stale: ${reloadWords("shop")}`]);
        expect(next.states()).toEqual(["starting", "live"]);
        // A later turn of the host's says nothing more of it either.
        expect(await next.call()).toBe('1 ok "v2"');
        expect(open.states()).toEqual([`not live: ${HELD_REASON}`, `stale: ${reloadWords("shop")}`]);
        expect(next.states()).toEqual(["starting", "live"]);
    });

    it("A HELD SUBSCRIPTION OF THE INSTANCE THAT ENDED WHICH THE CONNECT ITSELF PASSED ON (a page that connects is a moment of the app, and the wait was over) and the node had not answered is dropped with it: the page that connects is told that it is live, not that updates are on hold", async () => {
        const { h, open } = await running();
        const queries = () => h.sent().flatMap((r) => (r.query ? [r.query.sub] : []));
        h.subscribes("shop", 41);
        await until(() => queries().length === 1, "the plugin's subscription is on the socket");
        h.socket.refuses(queries()[0], 10);
        h.subscribes("shop", 42);
        await idle();
        expect(open.states()).toEqual([`not live: ${HELD_REASON}`]);
        // The wait since the refusal (2 s after the first) is over when the next page of the app connects.
        h.clock.now = 5000;
        upgraded(h, "shop", 12);
        const next = h.page("shop");
        await next.connect();
        await idle();
        // (The connect passed the held one on: the node was asked, for the instance that ran then.)
        expect(queries().length).toBe(2);
        expect(next.states()).toEqual(["starting", "live"]);
        // What the node answers to it now is nobody's: no page is told anything for it, and the page that connected stays live through its next action.
        h.socket.answer(queries()[1], 12);
        expect(await next.call()).toBe('1 ok "v2"');
        expect(next.states()).toEqual(["starting", "live"]);
        expect(open.states()).toEqual([`not live: ${HELD_REASON}`, `stale: ${reloadWords("shop")}`]);
    });

    it("THE NEW FILE DOES NOT START (it is no module; or the broker cannot read its schema): the page that connected is told why and is answered by neither plugin; the one that ran keeps running for the pages it has; the next page asks again", async () => {
        for (const how of ["no module", "refused by the broker"] as const) {
            const { h, open } = await running();
            const shows = h.page("shop", { shell: "home", ticket: 7n, session: 1 });
            await shows.connect();
            shows.said.length = 0;
            if (how === "no module") upgraded(h, "shop", 12, "broken");
            else {
                upgraded(h, "shop", 12);
                h.broker.refuses = "the schema of shop cannot be read";
            }
            const next = h.page("shop");
            await next.connect();
            const said = next.states().at(-1)!;
            expect(said, how).toMatch(/^stale: shop was updated on the network, and its new client plugin does not start: /);
            if (how === "refused by the broker") expect(said).toBe("stale: shop was updated on the network, and its new client plugin does not start: the schema of shop cannot be read");
            expect(await next.call(), how).toBe(`1 host unavailable ${said.slice("stale: ".length)}`);
            next.live(1);
            await until(() => next.lives().length > 0, "the live query is answered");
            expect(next.lives(), how).toEqual([`1 ended: ${said.slice("stale: ".length)}`]);
            // The page that was open: untouched, and answered by what still runs.
            expect(h.starts, how).toEqual(["shop v1"]);
            expect(open.states(), how).toEqual([]);
            expect(await open.call(), how).toBe('1 ok "v1"');
            // So is a channel that shows one stored action of the app: it stays with the plugin that runs.
            expect([shows.states(), await shows.call()], how).toEqual([[], '1 ok "v1"']);
            // Not settled: a page that connects after a good file is there is answered by it.
            h.broker.refuses = undefined;
            h.node.serves.set("shop", 3);
            const later = h.page("shop");
            await later.connect();
            expect(await later.call(), how).toBe('1 ok "v3"');
            expect(h.node.asked.length, how).toBe(2);
        }
    });

    it("THE NODE COULD NOT BE ASKED: nothing is known, so nothing changes (the page is answered by what runs) and nothing is settled (the next page asks again)", async () => {
        const { h } = await running();
        upgraded(h, "shop", 12);
        h.node.fails = "refused: the node did not give shop's client plugin (503)";
        const next = h.page("shop");
        await next.connect();
        expect(next.states()).toEqual(["starting", "live"]);
        expect(await next.call()).toBe('1 ok "v1"');
        expect(h.logs.some((line) => line.includes("shop: its client plugin could not be asked for again: refused: the node did not give shop's client plugin (503)"))).toBe(true);
        h.node.fails = undefined;
        const later = h.page("shop");
        await later.connect();
        expect(await later.call()).toBe('1 ok "v2"');
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12', 'shop if not "file-1" at 12']);
    });

    it("AN ANSWER THAT IS NOT KNOWN TO BE OF THE EVENT'S BLOCK settles nothing: a `same` comes without a stamp, and one asked for before the node was seen at that block leaves the mark (the next page asks again; after the block was seen, it is cleared)", async () => {
        const { h } = await running();
        // The site changed in block 12, which the node has not published yet: the host has seen it at 10.
        h.socket.events(12, [filesSite("shop")]);
        await h.page("shop").connect();
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12', 'shop if not "file-1" at 12']);
        h.socket.head(12);
        await h.page("shop").connect();
        await h.page("shop").connect();
        expect(h.node.asked.length).toBe(3);
        expect(h.starts).toEqual(["shop v1"]);
    });

    it("ANOTHER FILE of a block BEFORE the event's (the node did not get there in the time it waits) is started, and the mark stays: the next page asks again", async () => {
        const { h } = await running();
        h.socket.events(12, [filesSite("shop")]);
        h.node.serves.set("shop", 2);
        h.node.head = 11;
        const next = h.page("shop");
        await next.connect();
        expect(await next.call()).toBe('1 ok "v2"');
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12', 'shop if not "file-2" at 12']);
    });
});

describe("what the host could not hear it does not assume", () => {
    it("NO EVENT CONNECTION: every page that connects to a plugin that runs has its file asked for once, with no block to wait for; the same file restarts nothing", async () => {
        const { h } = await running("shop", false);
        await h.page("shop").connect();
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 0', 'shop if not "file-1" at 0']);
        expect(h.starts).toEqual(["shop v1"]);
        expect(h.connections).toHaveLength(0);
    });

    it("the page whose connect STARTS the plugin asks once, not twice; nor does a second page that connects while the file is on its way", async () => {
        const h = made();
        h.node.serves.set("shop", 1);
        const one = h.page("shop");
        const two = h.page("shop");
        h.host.attach(one.channel);
        h.host.attach(two.channel);
        await until(() => [one, two].every((p) => p.states().at(-1) === "live"), "both pages are live");
        expect(h.node.asked).toEqual(["shop"]);
    });

    it("THE CONNECTION BEGINS TO BE HEARD at a block: a plugin whose file is of a block before it is asked for once (what there was in between was not heard); one whose file is of that block or later is not", async () => {
        const h = made();
        h.node.serves.set("shop", 1);
        h.node.serves.set("tokens", 1);
        h.node.head = 9;
        await h.page("shop").connect();
        h.node.head = 10;
        await h.page("tokens").connect();
        h.socket.open(10);
        h.node.asked.length = 0;
        await h.page("tokens").connect();
        expect(h.node.asked).toEqual([]);
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 10']);
        // (10 was not seen published yet: asked once more, then no more.)
        h.socket.head(10);
        await h.page("shop").connect();
        await h.page("shop").connect();
        expect(h.node.asked.length).toBe(2);
    });

    it("THE CONNECTION DROPS: nothing is heard, and every page that connects asks again, until the next connection says from which block on it is heard", async () => {
        const { h } = await running();
        h.socket.head(10);
        await h.page("shop").connect();
        expect(h.node.asked).toEqual([]);
        h.socket.drops();
        await h.page("shop").connect();
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 0', 'shop if not "file-1" at 0']);
    });

    it("THE CHAIN SWITCHED FORKS (the node says events were lost): what each file was known to be of was of the other branch, and every plugin is asked for again", async () => {
        const { h } = await running();
        h.socket.head(10);
        await h.page("shop").connect();
        expect(h.node.asked).toEqual([]);
        h.socket.reset(9);
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 9']);
    });
});

describe("the services that tell of a changed site are heard apart", () => {
    it("ONE OF THEM IS NOT HEARD (the node no longer keeps the blocks for the `sites` app's own subscription, which was the socket's filter for `sites`): the host hears of changed sites only while EVERY ONE OF THE THREE is heard, also after a fork switch from which the other two are heard again: every page that connects asks", async () => {
        const { h } = await running();
        h.socket.head(10);
        h.node.serves.set("sites", 1);
        await h.page("sites").connect();
        h.subscribes("sites", 41);
        await until(() => h.sent().some((r) => r.query), "the subscription is on the socket");
        h.socket.gap(h.sent().find((r) => r.query)!.query!.sub);
        h.node.asked.length = 0;
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 0']);
        // The chain switches forks: `ipfs` and `setcode` are heard from block 11 on; `sites` is still not heard on this connection.
        h.socket.reset(11);
        h.node.head = 12;
        h.socket.head(12);
        h.node.asked.length = 0;
        await h.page("shop").connect();
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 0', 'shop if not "file-1" at 0']);
    });
});

describe("an app that had no client plugin has one now; an app whose plugin runs has none any more", () => {
    it("NONE BEFORE: the node said `not there`, the app's site changed, a page connects: the file is asked for plainly, started, and the page is answered by it; the page that was told `no client plugin` is told to load again", async () => {
        const h = made();
        const open = h.page("shop");
        await open.connect();
        expect(open.states()).toEqual(["starting", "stale: shop has no client plugin"]);
        h.socket.open(10, "tokens");
        h.node.asked.length = 0;
        h.told.length = 0;
        upgraded(h, "shop", 12, 1);
        expect(h.told).toEqual([]);
        const next = h.page("shop");
        await next.connect();
        expect(h.node.asked).toEqual(["shop if not - at 12"]);
        expect(await next.call()).toBe('1 ok "v1"');
        expect(open.states().at(-1)).toBe("stale: shop was updated on the network: reload this page");
    });

    it("NONE BEFORE and none now: nothing is started, and it is settled (the next page asks nothing)", async () => {
        const h = made();
        await h.page("shop").connect();
        h.socket.open(10, "tokens");
        h.node.asked.length = 0;
        upgraded(h, "shop", 12, null);
        const next = h.page("shop");
        await next.connect();
        expect(next.states()).toEqual(["starting", "stale: shop has no client plugin"]);
        await h.page("shop").connect();
        expect(h.node.asked).toEqual(["shop if not - at 12"]);
        expect(h.starts).toEqual([]);
    });

    it("NONE NOW (the site was removed: told with a site folder of zeros): the page that connects is refused as for an app that has none; the pages that were open are told to load again and what they had open is answered; the module that ran is asked nothing more and given nothing more", async () => {
        const { h, open } = await running();
        open.live(1);
        h.host.call(open.channel, 7, "wait", "[]");
        h.subscribes("shop", 41);
        await until(() => h.sent().some((r) => r.query), "the plugin's subscription is on the socket");
        upgraded(h, "shop", 12, null);
        const next = h.page("shop");
        await next.connect();
        expect(h.node.asked).toEqual(['shop if not "file-1" at 12']);
        expect(next.states()).toEqual(["starting", "stale: shop has no client plugin"]);
        expect(await next.call()).toBe("1 host unavailable shop has no client plugin");
        // The page that was open.
        expect(open.states().at(-1)).toBe("stale: shop was updated on the network: reload this page");
        expect(open.replies()).toEqual(["7 host unavailable shop has no client plugin"]);
        expect(open.lives()).toEqual(["1 v1", "1 ended: shop has no client plugin"]);
        expect(await open.call()).toBe("1 host unavailable shop was updated on the network: reload this page");
        // What the host held for the module: its subscription is the node's no more.
        expect(h.sent().at(-1)).toEqual({ unsubscribe: [accountNumber("shop")] });
        // The module is still in the broker (which cannot end one): whatever it asks of the host is refused.
        const answered = h.broker.answered.length;
        h.reads("shop", 55);
        h.subscribes("shop", 56);
        expect(h.broker.answered.slice(answered)).toEqual([
            '55 table error "host: shop has no client plugin on the network any more"',
            '56 error "host: shop has no client plugin on the network any more"',
        ]);
        expect(h.starts).toEqual(["shop v1"]);
    });

    it("NONE NOW, and a channel that shows one stored action of the app is open: it is told, once, to load again as a page that was open is, and its call is refused in those words", async () => {
        const { h } = await running();
        const shows = h.page("shop", { shell: "home", ticket: 7n, session: 1 });
        await shows.connect();
        shows.said.length = 0;
        upgraded(h, "shop", 12, null);
        await h.page("shop").connect();
        const words = reloadWords("shop");
        expect([shows.states(), await shows.call()]).toEqual([[`stale: ${words}`], `1 host unavailable ${words}`]);
    });

    it("NONE NOW, and the app's page had been told that a subscription of the plugin that ran was held: the page that connects is told that the app has no client plugin and NOTHING AFTER IT (no `live` for an app that has no plugin), whatever the host does next", async () => {
        const { h, open } = await running();
        const queries = () => h.sent().flatMap((r) => (r.query ? [r.query.sub] : []));
        h.subscribes("shop", 41);
        await until(() => queries().length === 1, "the plugin's subscription is on the socket");
        h.socket.refuses(queries()[0], 10);
        h.subscribes("shop", 42);
        await idle();
        expect(open.states()).toEqual([`not live: ${HELD_REASON}`]);
        upgraded(h, "shop", 12, null);
        const next = h.page("shop");
        await next.connect();
        expect(next.states()).toEqual(["starting", "stale: shop has no client plugin"]);
        // A LATER TURN OF THE HOST'S (the module, still in the broker, asks the host for something and is refused).
        h.reads("shop", 55);
        await idle();
        expect(next.states()).toEqual(["starting", "stale: shop has no client plugin"]);
        expect(open.states()).toEqual([`not live: ${HELD_REASON}`, `stale: ${reloadWords("shop")}`]);
    });
});

describe("a plugin that runs with no page of its own (another app's plugin addressed it): any page's connect is its moment", () => {
    /** The exchange's page is open, and its plugin addressed the wallet's: the broker asked the host for it. */
    const addressed = async (hears = true) => {
        const h = made();
        h.node.serves.set("exchange", 1);
        h.node.serves.set("tokens", 1);
        const open = h.page("exchange");
        await open.connect();
        h.hostCall("tokens", 0, "load_plugin", { app: "tokens" }, "host");
        await until(() => h.broker.loaded.length > 0, "the wallet's plugin is loaded for the plugin that addressed it");
        expect(h.broker.loaded).toEqual(["tokens true"]);
        if (hears) {
            h.socket.open(10, "exchange");
            h.socket.head(10);
        }
        h.node.asked.length = 0;
        return { h, open };
    };

    it("ONLY THE EXCHANGE IS OPEN, the wallet's plugin was upgraded, the exchange is loaded again: the wallet's plugin is the new one, before the exchange's page is answered", async () => {
        const { h, open } = await addressed();
        upgraded(h, "tokens", 12);
        h.host.detach(open.channel);
        const again = h.page("exchange");
        // Which plugin of the wallet runs AT THE MOMENT the exchange's page is told it is live: what the page then asks must reach the new one.
        const wallet: (number | undefined)[] = [];
        const send = again.channel.send;
        again.channel.send = (payload) => {
            if (payload.kind === "state" && payload.state.status === "live") wallet.push(h.runs.get("tokens"));
            send(payload);
        };
        await again.connect();
        expect(wallet).toEqual([2]);
        expect(h.node.asked).toEqual(['tokens if not "file-1" at 12']);
        expect(h.starts).toEqual(["exchange v1", "tokens v1", "tokens v2"]);
        expect(again.states()).toEqual(["starting", "live"]);
        expect(await again.call()).toBe('1 ok "v1"');
    });

    it("A MARKED PLUGIN THAT HAS A PAGE is left to that page's connect: another app's page connecting does not touch it", async () => {
        const { h } = await addressed();
        const wallet = h.page("tokens");
        await wallet.connect();
        wallet.said.length = 0;
        h.told.length = 0;
        upgraded(h, "tokens", 12);
        expect(h.told).toEqual([]);
        await h.page("exchange").connect();
        expect(h.node.asked).toEqual([]);
        expect(h.starts).toEqual(["exchange v1", "tokens v1"]);
        expect(wallet.states()).toEqual([]);
        expect(await wallet.call()).toBe('1 ok "v1"');
    });

    it("A MARKED PLUGIN WHOSE ONLY CHANNEL SHOWS ONE STORED ACTION is in use by it: another app's page connecting does not ask for it again, and the channel that shows is answered by the plugin it was loaded for; ONCE THAT CHANNEL IS GONE the next page's connect asks, and the new plugin starts", async () => {
        const { h } = await addressed();
        const shows = h.page("tokens", { shell: "home", ticket: 7n, session: 1 });
        await shows.connect();
        upgraded(h, "tokens", 12);
        await h.page("exchange").connect();
        expect([h.node.asked, h.starts, await shows.call()]).toEqual([[], ["exchange v1", "tokens v1"], '1 ok "v1"']);
        // THE CHANNEL THAT SHOWS IS GONE: nothing of the wallet's is attached any more, so the next page's connect is its moment.
        h.host.detach(shows.channel);
        await h.page("exchange").connect();
        expect([h.node.asked, h.starts]).toEqual([['tokens if not "file-1" at 12'], ["exchange v1", "tokens v1", "tokens v2"]]);
    });

    // A CHANNEL THAT SHOWS ONE STORED ACTION CONNECTS (the dock put its frame up at another app's asking): its connect
    // is its own app's moment only where the app's plugin answers no other document of the app's own site here (a page
    // of the app, or another channel that shows, that was not set apart).
    it("A MARKED PLUGIN THAT HAS A PAGE, and a channel that shows one stored action of it connects: the file is not asked for again, the open page is told nothing, and the channel that shows is answered by the plugin that runs", async () => {
        const { h } = await addressed();
        const wallet = h.page("tokens");
        await wallet.connect();
        wallet.said.length = 0;
        upgraded(h, "tokens", 12);
        const shows = h.page("tokens", { shell: "home", ticket: 7n, session: 1 });
        await shows.connect();
        expect([h.node.asked, h.starts, wallet.states(), await shows.call()]).toEqual([[], ["exchange v1", "tokens v1"], [], '1 ok "v1"']);
    });

    it("A MARKED PLUGIN WITH NO CHANNEL OF ITS OWN, and a channel that shows one stored action of it connects: it is the app's only channel, so the file is asked for again, and the channel is told it is live only when the new plugin runs", async () => {
        const { h } = await addressed();
        upgraded(h, "tokens", 12);
        const shows = h.page("tokens", { shell: "home", ticket: 7n, session: 1 });
        // Which plugin of the wallet runs AT THE MOMENT the channel is told it is live: what it then asks must reach the new one.
        const wallet: (number | undefined)[] = [];
        const send = shows.channel.send;
        shows.channel.send = (payload) => {
            if (payload.kind === "state" && payload.state.status === "live") wallet.push(h.runs.get("tokens"));
            send(payload);
        };
        await shows.connect();
        expect([h.node.asked, h.starts, wallet, await shows.call()]).toEqual([['tokens if not "file-1" at 12'], ["exchange v1", "tokens v1", "tokens v2"], [2], '1 ok "v2"']);
    });

    it("A MARKED PLUGIN WHOSE ONLY CHANNEL IS THE DOCK'S OWN, and a channel that shows one stored action of it connects: the dock's channel is no document of the app's site, so the file is asked for again and the channel that shows is answered by the new plugin; the dock's channel is told nothing and goes on with the plugin that runs", async () => {
        const { h } = await addressed();
        const dock = h.page("tokens", { shell: "home" });
        await dock.connect();
        dock.said.length = 0;
        upgraded(h, "tokens", 12);
        // (To ANOTHER app's page that connects the dock's channel is a channel of the app as ever: nothing is asked for it.)
        await h.page("exchange").connect();
        expect(h.node.asked).toEqual([]);
        const shows = h.page("tokens", { shell: "home", ticket: 7n, session: 1 });
        await shows.connect();
        expect([h.node.asked, h.starts, shows.states(), await shows.call()]).toEqual([['tokens if not "file-1" at 12'], ["exchange v1", "tokens v1", "tokens v2"], ["starting", "live"], '1 ok "v2"']);
        expect([dock.states(), await dock.call()]).toEqual([[], '1 ok "v2"']);
    });

    it("ONLY CHANNELS THAT WERE SET APART are attached beside it (a page and a channel that shows, each told to load again at an upgrade before), the file is another once more, and a channel that shows one stored action of the app connects: neither is answered by the plugin any more, so the file is asked for again and the channel that connects is answered by the new plugin; the two set apart are told nothing more", async () => {
        const { h, open } = await running();
        const before = h.page("shop", { shell: "home", ticket: 6n, session: 1 });
        await before.connect();
        upgraded(h, "shop", 12);
        const next = h.page("shop");
        await next.connect();
        const words = reloadWords("shop");
        expect([open.states().at(-1), before.states().at(-1)]).toEqual([`stale: ${words}`, `stale: ${words}`]);
        // The page that connected is gone: only the two that were set apart are attached.
        h.host.detach(next.channel);
        upgraded(h, "shop", 14, 3);
        h.node.asked.length = 0;
        open.said.length = 0;
        before.said.length = 0;
        // (To ANOTHER app's page that connects they are channels of the app as ever: only that page's own file is asked for.)
        h.node.serves.set("notes", 1);
        await h.page("notes").connect();
        expect(h.node.asked).toEqual(["notes"]);
        const shows = h.page("shop", { shell: "home", ticket: 7n, session: 1 });
        await shows.connect();
        expect([h.node.asked.slice(1), h.starts, shows.states(), await shows.call()]).toEqual([['shop if not "file-2" at 14'], ["shop v1", "shop v2", "notes v1", "shop v3"], ["starting", "live"], '1 ok "v3"']);
        expect([open.states(), before.states(), await open.call(), await before.call()]).toEqual([[], [], `1 host unavailable ${words}`, `1 host unavailable ${words}`]);
    });

    it("A MARKED PLUGIN WHOSE ONLY CHANNEL SHOWS ONE STORED ACTION, and a second such channel of it connects: the plugin is not replaced under the first; the file is not asked for again, and both are answered by the plugin that runs", async () => {
        const { h } = await addressed();
        const first = h.page("tokens", { shell: "home", ticket: 7n, session: 1 });
        await first.connect();
        upgraded(h, "tokens", 12);
        const second = h.page("tokens", { shell: "home", ticket: 8n, session: 1 });
        await second.connect();
        expect([h.node.asked, h.starts, await first.call(), await second.call()]).toEqual([[], ["exchange v1", "tokens v1"], '1 ok "v1"', '1 ok "v1"']);
    });

    it("A MARKED PLUGIN WHOSE ONLY CHANNEL SHOWS ONE STORED ACTION, and a PAGE of it connects: a page's connect is its own app's moment as ever; the file is asked for again, the page is answered by the new plugin, and the channel that shows is told to load again", async () => {
        const { h } = await addressed();
        const shows = h.page("tokens", { shell: "home", ticket: 7n, session: 1 });
        await shows.connect();
        upgraded(h, "tokens", 12);
        const wallet = h.page("tokens");
        await wallet.connect();
        expect([h.node.asked, h.starts, await wallet.call()]).toEqual([['tokens if not "file-1" at 12'], ["exchange v1", "tokens v1", "tokens v2"], '1 ok "v2"']);
        expect(shows.states().at(-1)).toBe(`stale: ${reloadWords("tokens")}`);
    });

    it("NOTHING MARKED, and the host hears the node: a page's connect asks for no plugin at all, and is made to wait for nothing", async () => {
        const { h } = await addressed();
        await h.page("exchange").connect();
        h.socket.events(12, [filesSite("mallory")]);
        const next = h.page("exchange");
        h.host.attach(next.channel);
        // (Read in the turn of the connect: what a page's connect waits for is kept until it is over.)
        expect((h.host as unknown as { waits: Map<unknown, unknown> }).waits.size).toBe(0);
        await until(() => next.states().at(-1) === "live", "the page is live");
        expect(h.node.asked).toEqual([]);
    });

    it("the host hears NOTHING: each page's connect asks once for each plugin that has no page (and for its own)", async () => {
        const { h } = await addressed(false);
        await h.page("exchange").connect();
        expect([...h.node.asked].sort()).toEqual(['exchange if not "file-1" at 0', 'tokens if not "file-1" at 0']);
    });
});
