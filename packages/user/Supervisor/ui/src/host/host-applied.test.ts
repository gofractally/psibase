// @vitest-environment node
// NO SURPRISES, in the host (host.ts; ./signed-applied.ts): a signed-in user's host listens for what the chain says
// was applied as them from the moment a page of theirs is here, in the ONE filter its socket has for `transact`; and
// a transaction this browser did not send is told to the dock, and to nobody else.
//
// What stands for the node keeps a socket's filter for a service as the node does: one, replaced by the next
// `subscribe` for it; an event is sent only if its kind bit and its event bit are both in that filter.
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { BLOCK_EVENT_BIT, KIND_HISTORY, KIND_UI, type SocketRequest, socketCodec } from "./codec";
import { type Channel, ClientHost, type HostDeps, type Payload } from "./host";
import { LAST_MS } from "./signed-applied";
import { type SignedStore, memorySigned } from "./signed-rows";
import { memorySubscribed } from "./subscribed";

const { record, field, list, nested, variant, tuple, bool, bytes, fixedBytes, u16, u32, u64, i64 } = psio;

const CHAIN = "c0ffee";
const T0 = 1_800_000_000_000;
const TRANSACT = accountNumber("transact");

const UiEventBody = record("UiEventBody", { service: u64, type: u64, data: field(bytes, { max: 2048 }) });
const Message = variant({
    EventsSubscribed: record("EventsSubscribed", { block: u32 }),
    EventsOfBlock: record("EventsOfBlock", { block: u32, sub: u32, events: list(nested(UiEventBody)) }),
    EventsReset: record("EventsReset", { block: u32 }),
    QueryResult: record("QueryResult", { sub: u32, block: u32, status: u16, body: bytes }),
    EventsGap: record("EventsGap", { sub: u32, oldest: u32 }),
});
const BlockEvent = record("BlockEvent", { blockNum: u32, time: i64, producer: u64, commitNum: u32, blockId: fixedBytes(32), previous: fixedBytes(32) });
const Args = tuple(record("Audience", { readers: list(u64), everyone: bool }), fixedBytes(32));
type Body = { service: bigint; type: bigint; data: Uint8Array };
const headIs = (block: number): Body => ({
    service: TRANSACT,
    type: (BigInt(KIND_UI) << 56n) | BLOCK_EVENT_BIT,
    data: BlockEvent.encodeChecked({ blockNum: block, time: 0n, producer: 1n, commitNum: 0, blockId: new Uint8Array(32), previous: new Uint8Array(32) }) as Uint8Array,
});
/** `transact`'s history event `applied` of `id`, to `readers`. */
const applied = (id: string, ...readers: string[]): Body => {
    const args = Args.encode([{ readers: readers.map(accountNumber), everyone: false }, Uint8Array.from(id.match(/../g)!, (h) => parseInt(h, 16))]);
    const data = new Uint8Array(8 + args.length);
    new DataView(data.buffer).setBigUint64(0, psio.methodToNumber("applied"), true);
    data.set(args, 8);
    return { service: TRANSACT, type: (BigInt(KIND_HISTORY) << 56n) | 2n, data };
};

type Fake = { sent: SocketRequest[]; onopen: any; onmessage: any; onclose: any; onerror: any; binaryType: string; send(d: unknown): void; close(): void };

const made = (options: { user?: string; told?: string; store?: SignedStore | null } = {}) => {
    const store = options.store === null ? undefined : (options.store ?? memorySigned());
    const clock = { now: T0 };
    let timers: { at: number; run: () => void; cleared: boolean }[] = [];
    const sockets: Fake[] = [];
    const logged: string[] = [];
    /** The filter the node has for transact on the connection there is. */
    let filter: { mask: bigint; kinds: number } | undefined;
    const host = new ClientHost({
        user: options.user ?? "alice",
        chain: CHAIN,
        session: 7,
        token: () => "the-token",
        loadPlugin: async () => undefined,
        subscribed: memorySubscribed(),
        headStamp: async () => 10,
        now: () => clock.now,
        setTimeout: (run: () => void, ms: number) => {
            const timer = { at: clock.now + ms, run, cleared: false };
            timers.push(timer);
            return timer;
        },
        clearTimeout: (handle: unknown) => {
            if (handle) (handle as { cleared: boolean }).cleared = true;
        },
        log: (line: string) => void logged.push(line),
        socket: {
            codec: {
                ...socketCodec,
                pack: (asked: SocketRequest) => {
                    sockets.at(-1)!.sent.push(asked);
                    for (const each of asked.subscribe ?? []) if (each.service === TRANSACT) filter = { mask: each.mask, kinds: each.kinds };
                    return socketCodec.pack(asked);
                },
            },
            accountNumber,
            connect: () => {
                const fake: Fake = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [], send: () => undefined, close: () => undefined };
                sockets.push(fake);
                return fake;
            },
        },
        ...(store ? { signedStore: store } : {}),
        ...(options.told ? { told: options.told } : {}),
    } as unknown as HostDeps);
    const says = (type: string, value: object) => {
        const packed = Message.encodeChecked({ type, value } as never) as Uint8Array;
        sockets.at(-1)!.onmessage!({ data: packed.buffer.slice(packed.byteOffset, packed.byteOffset + packed.byteLength) });
    };
    /** A page: of `app`, carried by the dock or at its own address; or the dock's own channel. */
    const page = (app: string, at: "dock" | "own address" | "the dock itself" = "dock") => {
        const sent: Payload[] = [];
        const channel: Channel = { app: at === "the dock itself" ? "home" : app, ...(at === "dock" ? { shell: "home" } : {}), page: true, send: (p) => void sent.push(p) };
        host.attach(channel);
        return { channel, of: <K extends Payload["kind"]>(kind: K) => sent.filter((p): p is Extract<Payload, { kind: K }> => p.kind === kind) };
    };
    const turn = async () => {
        for (let i = 0; i < 30; ++i) await Promise.resolve();
    };
    return {
        host,
        store,
        sockets,
        logged,
        page,
        clock,
        filter: () => filter,
        /** The connection is open and the node has answered its first request. */
        open: (block = 10) => {
            sockets.at(-1)!.onopen!({});
            says("EventsSubscribed", { block });
        },
        /** The node's events of `block`: those the filter for transact lets through, and the block itself. */
        emits: (block: number, ...events: Body[]) => {
            const through = [...events, headIs(block)].filter((e) => filter && (Number(e.type >> 56n) & filter.kinds) !== 0 && (e.type & ((1n << 56n) - 1n) & filter.mask) !== 0n);
            if (through.length) says("EventsOfBlock", { block, sub: 0, events: through });
        },
        /** Time passes: the timers due by then run, in order. */
        pass: async (ms: number) => {
            const end = clock.now + ms;
            await turn();
            for (;;) {
                const due = timers.filter((t) => !t.cleared && t.at <= end).sort((a, b) => a.at - b.at)[0];
                if (!due) break;
                timers = timers.filter((t) => t !== due);
                clock.now = Math.max(clock.now, due.at);
                due.run();
                await turn();
            }
            clock.now = end;
            await turn();
        },
    };
};

const ID = "5e".repeat(32);

describe("a signed-in user's host listens for what was applied as them", () => {
    it("FROM THE FIRST PAGE, though no plugin subscribes to anything: the connection is opened, and the one filter for transact is the block event's AND `applied`'s", async () => {
        const h = made();
        expect(h.sockets).toHaveLength(0);
        h.page("wallet", "own address");
        expect(h.sockets).toHaveLength(1);
        h.open();
        expect(h.filter()).toEqual({ mask: BLOCK_EVENT_BIT | 2n, kinds: KIND_UI | KIND_HISTORY });
        // (One filter for a service: nothing after it narrows it to one of the two.)
        expect(h.sockets[0].sent.flatMap((asked) => asked.subscribe ?? []).filter((each) => each.service === TRANSACT)).toHaveLength(1);
    });
    it("a guest's host, and a host with no log to hold it against, open no connection for it", () => {
        const guest = made({ user: "" });
        guest.page("wallet", "own address");
        const without = made({ store: null });
        without.page("wallet", "own address");
        expect([guest.sockets.length, without.sockets.length]).toEqual([0, 0]);
    });
});

describe("NOT SENT FROM THIS BROWSER is told to the dock, once, and to nobody else", () => {
    it("on a channel the dock's top page has to this host: which account, the id, the block the event named, when it was heard; a page at its own address is sent nothing", async () => {
        const h = made();
        const own = h.page("wallet", "own address");
        const carried = h.page("ex");
        h.open();
        h.clock.now = T0 + 1000;
        h.emits(11, applied(ID, "alice"));
        await h.pass(LAST_MS - 1);
        expect(carried.of("dock-signed-elsewhere")).toEqual([]);
        await h.pass(2);
        expect(carried.of("dock-signed-elsewhere")).toEqual([{ kind: "dock-signed-elsewhere", session: 7, account: "alice", id: ID, block: 11, at: T0 + 1000, name: ID.slice(0, 24) }]);
        expect(own.of("dock-signed-elsewhere")).toEqual([]);
        expect((await h.store!.list(CHAIN, "alice")).map((row) => [row.path, row.id, row.applied])).toEqual([["elsewhere", ID, { block: 11, at: T0 + 1000 }]]);
        // The node says the block's events again (its filter changed hands within the block): nothing more.
        h.emits(11, applied(ID, "alice"));
        await h.pass(LAST_MS + 1);
        expect(carried.of("dock-signed-elsewhere")).toHaveLength(1);
        expect(h.logged).toEqual([]);
    });
    it("A HOST WHOSE PLUGINS ARE TOLD A ROLE listens as the person all the same: what was applied as the role's account is no row and no notice, and the notice names the person", async () => {
        // (SIGNED-LOG.md, "Whose rows": no host listens as a role's account, so the dock is never posted a notice for one.)
        const h = made({ told: "llc" });
        const carried = h.page("ex");
        h.open();
        h.clock.now = T0 + 1000;
        const OTHER = "6f".repeat(32);
        h.emits(11, applied(OTHER, "llc"));
        h.emits(12, applied(ID, "alice"));
        await h.pass(LAST_MS + 1);
        expect(carried.of("dock-signed-elsewhere")).toEqual([{ kind: "dock-signed-elsewhere", session: 7, account: "alice", id: ID, block: 12, at: T0 + 1000, name: ID.slice(0, 24) }]);
        expect((await h.store!.list(CHAIN, "llc")).length).toBe(0);
        expect((await h.store!.list(CHAIN, "alice")).map((row) => [row.path, row.id])).toEqual([["elsewhere", ID]]);
    });
    it("the dock's own channel will do where it carries no page", async () => {
        const h = made();
        const dock = h.page("", "the dock itself");
        h.open();
        h.emits(11, applied(ID, "alice"));
        await h.pass(LAST_MS + 1);
        expect(dock.of("dock-signed-elsewhere").map((p) => p.id)).toEqual([ID]);
    });
    it("THE DOCK IS NOT OPEN: the row is written all the same, and it is said in the log that nobody was told", async () => {
        const h = made();
        h.page("wallet", "own address");
        h.open();
        h.emits(11, applied(ID, "alice"));
        await h.pass(LAST_MS + 1);
        expect((await h.store!.list(CHAIN, "alice")).map((row) => row.path)).toEqual(["elsewhere"]);
        expect(h.logged).toEqual([`transaction ${ID} was applied as alice in block 11 and was not sent from this browser; the dock is not open to be told`]);
    });
    it("what this browser sent, and what was applied as another account, tell nobody", async () => {
        const h = made();
        const carried = h.page("ex");
        await h.store!.put(CHAIN, { v: 1, name: "aa11", at: T0 - 500, path: "plugin", app: "ex", account: "alice", to: "", id: ID, actions: [], actionCount: 1, claims: 0, proofs: 1, size: 100 });
        h.open();
        h.emits(11, applied(ID, "alice"), applied("77".repeat(32), "bob"));
        await h.pass(LAST_MS + 1);
        expect(carried.of("dock-signed-elsewhere")).toEqual([]);
        expect((await h.store!.list(CHAIN, "alice")).map((row) => [row.path, row.applied?.block])).toEqual([["plugin", 11]]);
    });
    it("a host that ended tells nobody of what it was still looking for", async () => {
        const h = made();
        const carried = h.page("ex");
        h.open();
        h.emits(11, applied(ID, "alice"));
        await h.pass(100);
        h.host.end();
        await h.pass(LAST_MS + 1);
        expect(carried.of("dock-signed-elsewhere")).toEqual([]);
        expect(await h.store!.list(CHAIN, "alice")).toEqual([]);
    });
});
