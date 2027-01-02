// @vitest-environment node
// A PAGE'S LIVE QUERY THROUGH THE REAL `supervisor.wasm` AND A REAL CLIENT PLUGIN OF CONTRACT 6, driven by the host
// (host.ts) as a page's frame drives it. No node and no chain: the plugin (rust/psibase_broker/tests/live-plugin)
// keeps one text in memory and answers a live query with the query's bytes and that text.
//
// It runs where both modules are built, and is skipped where they are not:
//
//   (cd rust && cargo build --release -p psibase_broker --target wasm32-unknown-unknown)
//   (cd rust/psibase_broker/tests/live-plugin && cargo build --release --target wasm32-unknown-unknown \
//      && cargo build --release --target wasm32-unknown-unknown --features no-streams --target-dir target/no-streams)
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { accountName, accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { methodNumber } from "../method-number";
import { byNumber, channelOf, writtenWith } from "../test/named";
import type { AppKeyRequest, AppKeySaid } from "./app-keys";
import { memoryBackground } from "./background-store";
import { type TableStore, createTableStore, memoryBackend } from "./tables";
import { Broker, type HostCall, type Outcome } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload, toHex } from "./host";
import type { SubmitRequest } from "./host";
import { createPql } from "./pql";
import type { SealedRunRequest } from "./sealed-run";
import { showOf } from "../../../../../shared-ui/lib/show-record.ts";
import { memorySubscribed } from "./subscribed";
import { callOf } from "./transaction";
import { MAX_ENVELOPE, type PluginModule, compilePlugin, startPlugin } from "./wasm-module";

const ROOT = resolve(import.meta.dirname, "../../../../../..");
// A build names its own files (the ctest entry `Supervisor-live-wasm-test` of rust/CMakeLists.txt: the
// `supervisor.wasm` the build ships, and the plugin as that entry's two set-up entries build it). Where a file
// is named, nothing is skipped: a named file that is not there fails the test.
const NAMED = [process.env.LIVE_WASM_SUPERVISOR, process.env.LIVE_WASM_PLUGIN, process.env.LIVE_WASM_PLUGIN_NO_STREAMS];
const SUPERVISOR = NAMED[0] ?? `${ROOT}/rust/target/wasm32-unknown-unknown/release/psibase_broker.wasm`;
const PLUGIN = NAMED[1] ?? `${ROOT}/rust/psibase_broker/tests/live-plugin/target/wasm32-unknown-unknown/release/live_plugin.wasm`;
/** The same plugin built without streams: of contract 5, the oldest this host runs. */
const PLUGIN_NO_STREAMS =
    NAMED[2] ?? `${ROOT}/rust/psibase_broker/tests/live-plugin/target/no-streams/wasm32-unknown-unknown/release/live_plugin.wasm`;
const built = NAMED.some((file) => file !== undefined) || [SUPERVISOR, PLUGIN, PLUGIN_NO_STREAMS].every((file) => existsSync(file));

const turns = (ms = 30) => new Promise((r) => setTimeout(r, ms));
/** A query that is no text, and what the board answers it with while its text is `text`. */
const QUERY = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28]);
const answerOf = (text: string) => new Uint8Array([...QUERY, ...new TextEncoder().encode(text)]);
/** The bytes a hex text stands for. The vault's messages carry bytes; a page's call and the board's answers say bytes as hex. */
const fromHex = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (byte) => parseInt(byte, 16));

/** A host for nobody (no socket) whose app `board` has the plugin at `plugin`. `more`: what a test's host has besides. */
const made = (plugin: string, more: Partial<HostDeps> = {}) => {
    const host = new ClientHost({
        user: "",
        chain: "c0ffee",
        token: () => undefined,
        session: 1,
        broker: () => WebAssembly.compile(readFileSync(SUPERVISOR)),
        loadPlugin: async (app: string) => (app === "board" ? WebAssembly.compile(readFileSync(plugin)) : undefined),
        subscribed: memorySubscribed(),
        now: () => Date.now(),
        setTimeout: (run: () => void, ms: number) => setTimeout(run, ms),
        clearTimeout: (handle: unknown) => clearTimeout(handle as ReturnType<typeof setTimeout>),
        log: () => undefined,
        ...more,
    } as unknown as HostDeps);
    const page = async () => {
        const got: Payload[] = [];
        const channel: Channel = channelOf({ app: "board", send: (payload) => void got.push(payload) });
        host.attach(channel);
        for (let i = 0; i < 100 && !got.some((p) => p.kind === "state" && p.state.status === "live"); ++i) await turns();
        const of = <K extends Payload["kind"]>(kind: K) => got.filter((p): p is Extract<Payload, { kind: K }> => p.kind === kind);
        let last = 100;
        /** A plain call of the page's, answered. */
        const call = async (method: string, args: object = {}) => {
            const id = ++last;
            host.call(channel, id, method, JSON.stringify(args));
            await turns();
            const reply = of("reply").find((r) => r.id === id);
            if (!reply?.ok) throw new Error(`${method}: ${JSON.stringify(reply)}`);
            return JSON.parse(reply.json) as unknown;
        };
        return { channel, got, of, call };
    };
    return { host, page };
};

describe.skipIf(!built)("a plugin's table calls through the real supervisor.wasm and a real client plugin: keys and rows of bytes", () => {
    for (const [contract, plugin] of [
        [5, PLUGIN_NO_STREAMS],
        [6, PLUGIN],
    ] as const) {
        it(`contract ${contract}: a row written and read back by the plugin is the same bytes, under a key that is no text: an empty row, and a row of no text, larger than a page of memory, that changes`, async () => {
            const tables = createTableStore("alice", memoryBackend());
            const h = made(plugin, { user: "alice", tables });
            try {
                const board = await h.page();
                const seen: unknown[] = [];
                for (const [size, run] of [
                    [0, 0],
                    [65537, 1],
                    [65537, 2],
                ]) {
                    // (`table_probe` says whether the plugin read back what it wrote; the row is then read here, from the store.)
                    const same = await board.call("table_probe", { size, run });
                    const stored = await tables.get("board", "Probe", Uint8Array.of(255, 0, 128));
                    seen.push({ same, bytes: stored instanceof Uint8Array, length: stored?.length, head: [...(stored?.subarray(0, 5) ?? [])] });
                }
                expect(seen).toEqual([
                    { same: true, bytes: true, length: 0, head: [] },
                    { same: true, bytes: true, length: 65537, head: [129, 1, 0, 0, 0] },
                    { same: true, bytes: true, length: 65537, head: [130, 2, 0, 0, 0] },
                ]);
            } finally {
                h.host.end();
            }
        });

        it(`contract ${contract}: after a batch its check refused, the host's pages, forward and backward and continued by their cursors, are those of the library's own store`, async () => {
            const h = made(plugin, { user: "alice", tables: createTableStore("alice", memoryBackend()) });
            try {
                const board = await h.page();
                expect(await board.call("table_pages")).toBe(true);
            } finally {
                h.host.end();
            }
        });

        it(`contract ${contract}: a scan from the start, one after the key of no bytes and one after the last key say their rows, what lies beyond them and their two ends; the page of no rows has no ends`, async () => {
            const h = made(plugin, { user: "alice", tables: createTableStore("alice", memoryBackend()) });
            try {
                const board = await h.page();
                // (The plugin's own words for each page: its rows' keys in hex, `-` the key of no bytes; whether rows
                // lie after it and before it; its ends, `none` where it has none.)
                expect(await board.call("table_scans")).toEqual([
                    "rows -,00 after true before false ends - 00",
                    "rows 00,ff00 after false before true ends 00 ff00",
                    "rows  after false before true ends none none",
                ]);
            } finally {
                h.host.end();
            }
        });

        it(`contract ${contract}: a read by a key one byte over a key's most is answered in the broker's words, and the host's store is handed nothing for it`, async () => {
            const inner = createTableStore("alice", memoryBackend());
            /** Each call the host's store is handed, by name. */
            const handed: string[] = [];
            const tables: TableStore = {
                get: (app, table, key) => (handed.push("get"), inner.get(app, table, key)),
                scan: (app, table, page) => (handed.push("scan"), inner.scan(app, table, page)),
                apply: (app, writes) => (handed.push("apply"), inner.apply(app, writes)),
            };
            const h = made(plugin, { user: "alice", tables });
            try {
                const board = await h.page();
                // (First a write and a read within every most: this store is the one the host hands them to.)
                const within = [await board.call("table_probe", { size: 0, run: 0 }), [...handed]];
                expect([within, await board.call("table_refused"), handed.slice(2)]).toEqual([[true, ["apply", "get"]], "host: table_get: a table's key is at most 1024 bytes", []]);
            } finally {
                h.host.end();
            }
        });
    }
});

describe.skipIf(!built)("the most of an envelope a module sends, through the real supervisor.wasm and a real client plugin", () => {
    /** The lines of a log that say a module's delivery failed, or that the module stopped. */
    const ends = (log: string[]) => log.filter((line) => /trapped|stopped/.test(line));
    for (const [contract, plugin] of [
        [5, PLUGIN_NO_STREAMS],
        [6, PLUGIN],
    ] as const) {
        it(`contract ${contract}: bytes of exactly the most, handed to the host by the import itself, are taken and the plugin goes on; of one byte more they are refused: the module is ended, the page's call ends in words and the log says the most`, async () => {
            const log: string[] = [];
            const h = made(plugin, { log: (line: string) => void log.push(line) });
            try {
                const board = await h.page();
                // (`send_raw` answers the size it handed over; `evaluated` is any call after it.)
                const taken = [await board.call("send_raw", { size: MAX_ENVELOPE }), await board.call("evaluated"), ends(log)];
                const id = 900;
                h.host.call(board.channel, id, "send_raw", JSON.stringify({ size: MAX_ENVELOPE + 1 }));
                await turns();
                expect([taken, board.of("reply").filter((reply) => reply.id === id), ends(log)]).toEqual([
                    [34603008, 0, []],
                    [{ kind: "reply", id, ok: false, source: "plugin", message: "instance-ended: the module stopped" }],
                    ["[board] trapped: an envelope is at most 34603008 bytes", "[broker] board stopped: the module trapped"],
                ]);
            } finally {
                h.host.end();
            }
        });
    }

    it("bytes over the most that a host hands the broker all the same are not kept there: the delivery fails in the most's words, the module is ended and its call ends in words; a second such module leaves the broker's memory no envelope larger; and the broker goes on", async () => {
        const broker = await Broker.start(await WebAssembly.compile(readFileSync(SUPERVISOR)), "", "c0ffee", () => undefined);
        const memory = (broker as unknown as { exports: { memory: WebAssembly.Memory } }).exports.memory;
        /**
         * `app`'s real plugin behind a host that, where `slips`, hands on with what the module sent at its second
         * delivery (its first is its login) bytes of one over the most that passed no `send`.
         */
        const added = async (app: string, slips: boolean): Promise<void> => {
            const real = await startPlugin(app, await compilePlugin(app, readFileSync(PLUGIN)), () => undefined);
            let deliveries = 0;
            const module: PluginModule = {
                name: real.name,
                contract: real.contract,
                schema: () => real.schema(),
                deliver: (envelope) => {
                    const left = real.deliver(envelope);
                    return slips && ++deliveries === 2 ? { sent: [...left.sent, new Uint8Array(MAX_ENVELOPE + 1)], trapped: left.trapped } : left;
                },
            };
            broker.addPlugin(app, module, Date.now());
            broker.listen(app);
        };
        /** What the view's call of `app` came to: whether it was made, its answers, and what the broker's log says stopped. */
        const called = (app: string) => {
            const out: Outcome = broker.call(app, "evaluated", "{}", Date.now());
            return { error: out.error, answers: out.outside.filter((o) => o.inReplyTo === out.request).map((o) => [o.method, o.json]), stopped: ends(out.log) };
        };
        const ended = (app: string) => ({ error: null, answers: [["error", JSON.stringify("instance-ended: the module stopped")]], stopped: [`${app} stopped: an envelope is at most 34603008 bytes`] });
        await added("board", true);
        const first = called("board");
        const held = memory.buffer.byteLength;
        await added("shop", true);
        const second = called("shop");
        const grown = memory.buffer.byteLength - held;
        await added("desk", false);
        expect([first, second, grown < MAX_ENVELOPE, called("desk")]).toEqual([ended("board"), ended("shop"), true, { error: null, answers: [["ok", "0"]], stopped: [] }]);
    });
});

describe.skipIf(!built)("a page's live query through the real supervisor.wasm and a plugin of contract 6", () => {
    it("is answered at once and again after a change, in the plugin's own bytes; stopped, the plugin evaluates no more; a page that goes is stopped at the plugin too", async () => {
        const h = made(PLUGIN);
        const board = await h.page();
        h.host.live(board.channel, 1, QUERY);
        await turns();
        expect(board.of("live")).toEqual([{ kind: "live", id: 1, block: 1, pending: false, followed: true, answer: answerOf("first") }]);
        expect(board.of("live")[0].answer).toBeInstanceOf(Uint8Array);
        // What the plugin reads changes: the next answer, unasked. (`pending`: the board says so of a text that ends in `?`.)
        await board.call("write", { text: "second?" });
        expect(board.of("live")).toHaveLength(2);
        expect(board.of("live")[1]).toEqual({ kind: "live", id: 1, block: 2, pending: true, followed: true, answer: answerOf("second?") });
        expect(await board.call("evaluated")).toBe(2);
        // The page stops it: nothing more comes, and the plugin evaluates for nobody.
        h.host.liveStop(board.channel, 1);
        await board.call("write", { text: "third" });
        expect(board.of("live")).toHaveLength(2);
        expect(board.of("live-end")).toEqual([]);
        expect(await board.call("evaluated")).toBe(2);
        // Opened again it is answered as of now; then the page goes away.
        h.host.live(board.channel, 2, QUERY);
        await turns();
        expect(board.of("live")[2]).toEqual({ kind: "live", id: 2, block: 3, pending: false, followed: true, answer: answerOf("third") });
        h.host.detach(board.channel);
        const next = await h.page();
        expect(await next.call("evaluated")).toBe(3);
        await next.call("write", { text: "fourth" });
        expect(await next.call("evaluated")).toBe(3);
        expect(board.of("live")).toHaveLength(3);
        h.host.end();
    });

    it("stays open, with nothing said, for as long as what it reads does not change: past the time a request has", async () => {
        let now = 1_000_000;
        const h = made(PLUGIN);
        (h.host as unknown as { deps: { now(): number } }).deps.now = () => now;
        const board = await h.page();
        h.host.live(board.channel, 1, QUERY);
        await turns();
        expect(board.of("live")).toHaveLength(1);
        // Ten times a request's time later the broker is told the time, and the query is as it was.
        now += 10 * 120_000;
        const inner = h.host as unknown as { broker: { tick(now: number): unknown }; process(outcome: unknown): void };
        inner.process(inner.broker.tick(now));
        expect(board.of("live-end")).toEqual([]);
        await board.call("write", { text: "later" });
        expect(board.of("live").at(-1)).toEqual({ kind: "live", id: 1, block: 2, pending: false, followed: true, answer: answerOf("later") });
        // (`followed`: the board says it is not of a text that ends in `~`; the plugin's word reaches the page as it is.)
        await board.call("write", { text: "away~" });
        expect(board.of("live").at(-1)).toEqual({ kind: "live", id: 1, block: 3, pending: false, followed: false, answer: answerOf("away~") });
        h.host.end();
    });

    it("ends in words when the plugin's answer is more than a stream carries", async () => {
        const h = made(PLUGIN);
        const board = await h.page();
        h.host.live(board.channel, 1, new TextEncoder().encode("big"));
        await turns(200);
        expect(board.of("live")).toEqual([]);
        const ends = board.of("live-end");
        expect(ends).toHaveLength(1);
        expect(ends[0].message).toMatch(/ bytes is more than a stream carries \(8388608 bytes\)$/);
        h.host.end();
    });

    it("of a plugin built without streams is refused in words, and the plugin is not asked; its calls are answered as ever", async () => {
        const h = made(PLUGIN_NO_STREAMS);
        const board = await h.page();
        h.host.live(board.channel, 1, QUERY);
        await turns();
        expect(board.of("live-end")).toEqual([
            { kind: "live-end", id: 1, message: "board's client plugin answers no live query: it is of contract 5, and only a module of contract 6 answers more than once" },
        ]);
        expect(await board.call("evaluated")).toBe(0);
        h.host.end();
    });
});

// THE BYTE VALUES OF A PAGE'S CALL THROUGH THE SAME TWO REAL MODULES (host.ts `call`, broker.ts `callBeside`,
// rust/psibase_broker/src/wasm.rs `beside`, `call_beside`): the plugin's `turned(image, name)` answers with the
// bytes it was given, last first, and how many they were. Packed and unpacked as a page's library does
// (common-lib `packBeside`, `unpackBeside`).
describe.skipIf(!built)("the byte values of a page's call through the real supervisor.wasm and a real plugin", () => {
    /** Every byte value there is, and some that are no text in any encoding: a hop that made text or numbers of them would not give them back. */
    const IMAGE = new Uint8Array([...Array(256).keys(), 0xff, 0xfe, 0, 0xc3, 0x28, 0x0a]);
    /** A page's call with byte values, as its library makes it; the reply as the page is sent it. */
    const call = async (h: ReturnType<typeof made>, board: Awaited<ReturnType<ReturnType<typeof made>["page"]>>, id: number, method: string, args: object, how: { marker?: string; alter?: (json: string) => string } = {}) => {
        const { packBeside } = await import("@psibase/common-lib/messaging");
        const packed = packBeside(args, how.marker);
        h.host.call(board.channel, id, method, how.alter ? how.alter(packed.json) : packed.json, packed.beside);
        await turns();
        return { reply: board.of("reply").find((r) => r.id === id), packed };
    };

    for (const [name, plugin] of [
        ["of contract 6", PLUGIN],
        ["built without streams", PLUGIN_NO_STREAMS],
    ] as const)
        it(`a plugin ${name} is given the bytes the page gave and its answer's bytes come back as bytes, each one as it is`, async () => {
            const { unpackBeside } = await import("@psibase/common-lib/messaging");
            const h = made(plugin);
            const board = await h.page();
            const { reply, packed } = await call(h, board, 1, "turned", { image: IMAGE, name: "me" });
            // (What went in held no text and no number of the image.)
            expect(packed.json).toBe(`{"image":"${packed.beside.marker}00000000","name":"me"}`);
            if (!reply?.ok) throw new Error(JSON.stringify(reply));
            expect(reply.beside!.bytes).toHaveLength(1);
            expect(reply.beside!.bytes[0]).toBeInstanceOf(Uint8Array);
            expect(reply.json).toBe(`{"name":"me","count":${IMAGE.length},"image":"${reply.beside!.marker}00000000"}`);
            const got = unpackBeside(reply.json, reply.beside!) as { name: string; count: number; image: Uint8Array };
            expect(got.image).toBeInstanceOf(Uint8Array);
            expect([...got.image]).toEqual([...IMAGE].reverse());
            expect([got.name, got.count]).toEqual(["me", IMAGE.length]);
            h.host.end();
        });

    it("an empty byte value, and one of a megabyte, are carried as they are", async () => {
        const { unpackBeside } = await import("@psibase/common-lib/messaging");
        const h = made(PLUGIN);
        const board = await h.page();
        const none = await call(h, board, 1, "turned", { image: new Uint8Array(0), name: "" });
        if (!none.reply?.ok) throw new Error(JSON.stringify(none.reply));
        expect(unpackBeside(none.reply.json, none.reply.beside!)).toEqual({ name: "", count: 0, image: new Uint8Array(0) });
        const big = Uint8Array.from({ length: 1024 * 1024 }, (_, i) => (i * 31 + (i >> 8)) & 0xff);
        const sent = await call(h, board, 2, "turned", { image: big, name: "big" });
        if (!sent.reply?.ok) throw new Error(JSON.stringify(sent.reply));
        const got = unpackBeside(sent.reply.json, sent.reply.beside!) as { count: number; image: Uint8Array };
        expect(got.count).toBe(big.length);
        expect(Buffer.from(got.image).equals(Buffer.from(big).reverse())).toBe(true);
        // And many calls leave the module able to take the next (what was given is let go of).
        for (let i = 0; i < 20; ++i) expect((await call(h, board, 10 + i, "turned", { image: big, name: "again" })).reply?.ok).toBe(true);
        h.host.end();
    });

    it("a byte value where the method takes text, or where it takes nothing of that name, is refused in words and the plugin is not called", async () => {
        const h = made(PLUGIN);
        const board = await h.page();
        const asText = await call(h, board, 1, "write", { text: IMAGE });
        expect(asText.reply).toMatchObject({ ok: false, source: "host", code: "bad-arguments", message: "the arguments of write(text: string): a byte value was sent where text is taken" });
        const unknown = await call(h, board, 2, "turned", { image: IMAGE, name: "x", other: new Uint8Array([1]) });
        expect(unknown.reply).toMatchObject({ ok: false, source: "host", code: "bad-arguments" });
        expect((unknown.reply as { message: string }).message).toMatch(/the byte value 1 was sent where the method takes no bytes$/);
        const none = await call(h, board, 3, "evaluated", { image: IMAGE });
        expect((none.reply as { message: string }).message).toMatch(/the byte value 0 was sent where the method takes no bytes$/);
        // (The text the board holds is the one it began with: nothing was written.)
        h.host.live(board.channel, 9, QUERY);
        await turns();
        expect(board.of("live")[0].answer).toEqual(answerOf("first"));
        h.host.end();
    });

    it("more than 8 MiB of byte values is refused by the host in words; hex text in a call with byte values, and a call without any, are read as before", async () => {
        const h = made(PLUGIN);
        const board = await h.page();
        h.host.call(board.channel, 1, "turned", "{}", { marker: "0".repeat(32), bytes: [new Uint8Array(8 * 1024 * 1024 + 1)] });
        await turns();
        expect(board.of("reply").find((r) => r.id === 1)).toMatchObject({ ok: false, code: "bad-arguments", message: "the byte values of a call are bytes, at most 8388608 of them together (8 MiB)" });
        // A call without byte values: hex text in, hex text out, nothing beside (the form it had).
        h.host.call(board.channel, 2, "turned", JSON.stringify({ image: "0001FF", name: "hex" }));
        await turns();
        expect(board.of("reply").find((r) => r.id === 2)).toEqual({ kind: "reply", id: 2, ok: true, json: `{"name":"hex","count":3,"image":"FF0100"}` });
        // A list of numbers was never bytes to the plugin's schema, and is not now.
        h.host.call(board.channel, 3, "turned", JSON.stringify({ image: [0, 1, 255], name: "numbers" }));
        await turns();
        expect(board.of("reply").find((r) => r.id === 3)).toMatchObject({ ok: false, code: "bad-arguments" });
        h.host.end();
    });
});

// SENDING IN THE BACKGROUND THROUGH THE SAME TWO REAL MODULES (../../../BACKGROUND-SEND.md). The board's plugin asks
// the person once (`host::background_ask`), asks for one wake (`host::wake_at`) and, when the wake comes, sends its
// own action under its words with nobody's call behind it (`submit_under`). What the broker stamps on that
// transaction and hands on beside it (`permission`: rust/psibase_broker/src/wasm.rs, `host_call`) is the real one
// here, and so is the JSON of the three calls and of their answers. The dock is told of what was sent, once, in the
// words the real plugin gave and the real broker handed on.
// The clock and every wait of a second or more are the test's own; each wait here is for the thing itself.
describe.skipIf(!built)("sending in the background through the real supervisor.wasm and a real plugin", () => {
    /** The host's clock at the start (ms), and the board's time: an hour on (unix seconds). */
    const T0 = 1_800_000_000_000;
    const AT = T0 / 1000 + 3600;
    const WORDS = "stamp the board at its time";
    const REASON = "Stamp the board when its time comes";
    const OFF = `host: no page asked for this transaction: "Background transactions" is not switched on for board as alice on this device`;
    type Timer = { run: () => void; ms: number; cleared: boolean; real?: ReturnType<typeof setTimeout> };
    /** The id of the transaction that was pushed, as whoever signed says it (32 bytes, made up), and as the plugin writes it. */
    const TX_ID = Uint8Array.from({ length: 32 }, (_, i) => 0xc0 + i);
    const TX_HEX = Array.from(TX_ID, (b) => b.toString(16).padStart(2, "0")).join("");

    /**
     * A host for alice (no node) whose app `board` has the plugin, with a page of it open in the dock.
     * `signer`: what whoever signs says of the transaction's id; no `id`: it does not say.
     */
    const signedIn = async (signer: { id?: Uint8Array } = { id: TX_ID }) => {
        const clock = { now: T0 };
        const timers: Timer[] = [];
        const submitted: SubmitRequest[] = [];
        const store = memoryBackground();
        /** Looked at again each time the host says, sets or sends something. */
        const looks: (() => void)[] = [];
        const happened = () => looks.splice(0).forEach((look) => look());
        const until = <T>(look: () => T | undefined | false) =>
            new Promise<T>((resolve) => {
                const again = () => {
                    const found = look();
                    if (found) resolve(found);
                    else looks.push(again);
                };
                again();
            });
        const host = new ClientHost({
            user: "alice",
            chain: "c0ffee",
            token: () => undefined,
            session: 1,
            broker: () => WebAssembly.compile(readFileSync(SUPERVISOR)),
            loadPlugin: async (app: string) => (app === "board" ? WebAssembly.compile(readFileSync(PLUGIN)) : undefined),
            subscribed: memorySubscribed(),
            backgroundStore: store,
            submit: async (request: SubmitRequest) => (submitted.push(request), happened(), { ...signer, block: 12 }),
            headStamp: async () => 12,
            query: async () => {
                throw new Error("no node is asked here");
            },
            now: () => clock.now,
            // A wait of a second or more is the test's to end (a wake); the host's own short turns run as they are.
            setTimeout: (run: () => void, ms: number) => {
                const timer: Timer = { run, ms, cleared: false };
                if (ms < 1000) timer.real = setTimeout(run, ms);
                timers.push(timer);
                happened();
                return timer;
            },
            clearTimeout: (handle: unknown) => {
                const timer = handle as Timer | undefined;
                if (!timer) return;
                timer.cleared = true;
                clearTimeout(timer.real);
            },
            log: () => undefined,
        } as unknown as HostDeps);
        const got: Payload[] = [];
        const channel: Channel = channelOf({ app: "board", shell: "home", page: true, send: (payload) => (got.push(payload), happened()) });
        host.attach(channel);
        await until(() => got.some((p) => p.kind === "state" && p.state.status === "live"));
        const of = <K extends Payload["kind"]>(kind: K) => got.filter((p): p is Extract<Payload, { kind: K }> => p.kind === kind);
        let last = 100;
        /** A call of the board's page to the board's plugin, answered. */
        const call = async (method: string, args: object = {}) => {
            const id = ++last;
            host.call(channel, id, method, JSON.stringify(args));
            const reply = await until(() => of("reply").find((r) => r.id === id));
            if (!reply.ok) throw new Error(`${method}: ${JSON.stringify(reply)}`);
            return JSON.parse(reply.json) as unknown;
        };
        /** The waits of a second or more that are set and not ended. */
        const waits = () => timers.filter((t) => !t.cleared && t.ms >= 1000);
        return { host, clock, timers, waits, submitted, store, until, channel, of, call };
    };

    it("the board asks the person once, is woken at its time and not before, and what it then sends of its own accord is signed under its words; switched off, its next is refused and told why", async () => {
        const h = await signedIn();
        // Never asked: not on.
        expect(await h.call("may")).toBe(false);
        // The board's page has its plugin ask: the dock is asked on that page's channel, in the board's own words,
        // and the dock's answer is the call's.
        const asking = h.call("ask", { reason: REASON });
        const asked = await h.until(() => h.of("dock-background-ask")[0]);
        expect(asked).toEqual({ kind: "dock-background-ask", session: 1, ask: asked.ask, app: "board", reason: REASON });
        h.host.backgroundAnswered(h.channel, asked.ask, "allow");
        expect(await asking).toBe(true);
        expect(await h.store.get("c0ffee", "alice", "board")).toMatchObject({ on: true, reason: REASON });
        expect(await h.call("may")).toBe(true);
        // One wake, an hour on: the call that asked for it is answered at once, and the host waits the hour.
        await h.call("arm", { at: AT, words: WORDS });
        const hour = await h.until(() => h.waits().find((t) => t.ms === 3_600_000));
        expect(h.waits().filter((t) => t.ms === 3_600_000)).toEqual([hour]);
        // The timer comes a second early: the board is not woken; the host waits the second that is left.
        h.clock.now = AT * 1000 - 1000;
        const before = h.timers.length;
        hour.run();
        expect(h.timers.slice(before).map((t) => t.ms)).toEqual([1000]);
        expect(h.submitted).toEqual([]);
        // At its time the board is woken, and sends.
        const second = h.timers[before];
        h.clock.now = AT * 1000;
        second.run();
        // (The plugin is handed the packed `Applied` through the broker's `host_applied`, and in it the transaction's id as
        // whoever signed said it: 32 bytes, which the plugin writes as 64 hex digits.)
        expect(await h.call("sent", { count: 1 })).toEqual([`applied ${TX_HEX}`]);
        // THE DOCK IS TOLD, on the board's page's channel: the board, when, applied, no fuel figure, and the board's words as the board gave them.
        const told = [{ kind: "dock-background-acted", session: 1, app: "board", at: AT * 1000, fuel: "", applied: true, words: WORDS }];
        expect(h.of("dock-background-acted")).toEqual(told);
        // What was signed: the board's own action, as the board's own (nobody's call at its root, nothing to
        // confirm, no other app's part), through the board's open page, marked with the words it was sent under.
        // (The action is its two numbers, as the broker's packed record holds it and as the host hands it on.)
        expect(h.submitted).toEqual([
            {
                actions: [byNumber({ service: "board", method: "stamp", data: new Uint8Array([1, 2, 3]) })],
                confirm: false,
                app: "board",
                origin: "board",
                under: accountNumberFromString("board"),
                background: { words: WORDS },
                channel: h.channel,
            },
        ]);
        // The person switches it off: the board's next (its time is past: woken at once) is refused, and is told why.
        await h.store.set("c0ffee", "alice", "board", false);
        expect(await h.call("may")).toBe(false);
        await h.call("arm", { at: AT - 60, words: WORDS });
        expect(await h.call("sent", { count: 2 })).toEqual([`applied ${TX_HEX}`, OFF]);
        expect(h.submitted).toHaveLength(1);
        // (Nothing was sent for it, and nothing more is told.)
        expect(h.of("dock-background-acted")).toEqual(told);
        h.host.end();
    });

    it("WHOEVER SIGNED DID NOT SAY THE TRANSACTION'S ID: the plugin is told that it was applied, and no id; none is made up for it", async () => {
        const h = await signedIn({});
        await h.store.set("c0ffee", "alice", "board", true, REASON);
        // (Its time is past: the board is woken at once, and sends.)
        await h.call("arm", { at: AT - 7200, words: WORDS });
        expect(await h.call("sent", { count: 1 })).toEqual(["applied"]);
        h.host.end();
    });

    it("a wake that a later one replaces ends in words; and what the board sends without words is refused in words", async () => {
        const h = await signedIn();
        await h.store.set("c0ffee", "alice", "board", true, REASON);
        await h.call("arm", { at: AT, words: WORDS });
        const first = await h.until(() => h.waits().find((t) => t.ms === 3_600_000));
        // A second wake, for a time that is past: the first ends, told so; the second comes at once, and its
        // transaction (no words) is refused.
        await h.call("arm", { at: AT - 7200, words: "" });
        expect(await h.call("sent", { count: 2 })).toEqual([
            "wake: host: wake_at: replaced by a later wake",
            "host: no page asked for this transaction: the words it is sent under: no words",
        ]);
        expect(first.cleared).toBe(true);
        expect([h.submitted, h.of("dock-background-acted")]).toEqual([[], []]);
        h.host.end();
    });

    it("A WAKE ASKED FOR INSIDE A CALL THE DOCK MARKED AS A READ: what the plugin sends of its own accord when the wake comes is refused by the broker in the mark's words and nothing is handed on to be signed, though the switch is on and a page of the app is open; the same wake asked for in a call of that page is followed by a send that is signed", async () => {
        const h = await signedIn();
        await h.store.set("c0ffee", "alice", "board", true, REASON);
        // THE DOCK'S OWN CHANNEL to the board's plugin, beside the board's page: the dock asks for itself on it, and
        // the frame says of the call that it only reads. (The wake's time is past: the board is woken at once.)
        const docks: Channel = channelOf({ app: "board", shell: "home", send: () => undefined });
        h.host.attach(docks);
        h.host.call(docks, 1, "arm", JSON.stringify({ at: AT - 7200, words: WORDS }), undefined, true);
        const read = [await h.call("sent", { count: 1 }), h.submitted.length];
        await h.call("arm", { at: AT - 7200, words: WORDS });
        const press = [await h.call("sent", { count: 2 }), h.submitted.length];
        const refused = "host: submit_under: this call may only read: the dock asked for itself, with no press of the person behind it";
        expect([read, press]).toEqual([
            [[refused], 0],
            [[refused, `applied ${TX_HEX}`], 1],
        ]);
        h.host.end();
    });
});

// WHAT ACCOUNTS ARE CALLED, THROUGH THE SAME TWO REAL MODULES: the plugin's `named(numbers)` asks the host
// `account_names` and its `account(spelling)` asks `account_of` (psibase_client_plugin::host), as any plugin
// does. The real broker stamps the asking app and writes 64-bit numbers as strings of digits both ways
// (rust/psibase_broker/src/wasm.rs); the host (host.ts) answers from a played Accounts, through its own
// resolver (pql.ts). The rule itself is account-names.test.ts's: here it is the wire between the two.
describe.skipIf(!built)("a plugin's account_names and account_of through the real supervisor.wasm and a real plugin", () => {
    const long = accountNumberFromString("a-very-long-account-name");
    const alice = accountNumberFromString("alice");
    const unregistered = accountNumberFromString("another-long-name-12345");
    /** A host (of `user`; none: nobody's) whose Accounts has the one long name; every request to it, as the texts of the numbers asked. */
    const named = (plugin: string, user = "") => {
        const asked: string[][] = [];
        const pql = createPql({
            schema: async () => undefined,
            post: async (app, _contentType, body) => {
                expect(app).toBe("accounts");
                const query = new TextDecoder().decode(body);
                const list = JSON.parse(query.slice(query.indexOf("["), query.lastIndexOf("]") + 1)) as string[];
                asked.push(list);
                const said = list.map((text) => (text === accountName(long) ? "a-very-long-account-name" : null));
                return { body: new TextEncoder().encode(JSON.stringify({ data: { accountNames: said } })), block: 0 };
            },
        });
        return { ...made(plugin, { pql, user }), asked };
    };

    for (const [name, plugin] of [
        ["of contract 6", PLUGIN],
        ["built without streams", PLUGIN_NO_STREAMS],
    ] as const)
        it(`a plugin ${name} is answered the names in the order it asked, and the number of a typed name, each 64 bits whole`, async () => {
            const h = named(plugin);
            const board = await h.page();
            // (The numbers are above what a JSON number holds: a hop that made numbers of them would not give them back.)
            expect(long > BigInt(Number.MAX_SAFE_INTEGER)).toBe(true);
            expect(await board.call("named", { numbers: [String(long | 2n), String(alice), String(unregistered)] })).toEqual([
                "a-very-long-account-name+2",
                "alice",
                accountName(unregistered),
            ]);
            // One request for the two that are not readable, asked as the app the broker says: the same again asks only for the miss.
            expect(h.asked).toEqual([[accountName(long), accountName(unregistered)]]);
            expect(await board.call("named", { numbers: [String(long)] })).toEqual(["a-very-long-account-name"]);
            expect(h.asked).toHaveLength(1);
            // A number that fits a JSON number is written as one by the broker (`e` is 2^52, and nobody is 0): read all the same.
            expect(await board.call("named", { numbers: [String(accountNumberFromString("e")), "0"] })).toEqual(["e", ""]);
            expect(h.asked).toHaveLength(1);
            // A typed name: its number in digits, whole; none where nobody registered it. Nobody is signed in: the user's number is 0
            // (which the broker writes a page as the JSON number it fits).
            expect(await board.call("account", { spelling: "a-very-long-account-name" })).toEqual({ number: String(long), me: 0, mine: false });
            expect(await board.call("account", { spelling: "another-long-name-12345" })).toEqual({ number: null, me: 0, mine: false });
            expect(await board.call("account", { spelling: "Not A Name" })).toEqual({ number: null, me: 0, mine: false });
            expect(h.asked.slice(1)).toEqual([[accountName(long)], [accountName(unregistered)]]);
            // More than the host names at once: the host's refusal is the plugin's call's failure, in the host's words.
            h.asked.length = 0;
            const crowd = Array.from({ length: 65 }, (_, i) => String(long + (BigInt(i + 1) << 8n)));
            await expect(board.call("named", { numbers: crowd })).rejects.toThrow(/at most 64 accounts are named at once: 65 were asked/);
            expect(h.asked).toEqual([]);
            h.host.end();
        });

    it("the signed-in user's number is the number of the name signed in with, where that name is not readable from it", async () => {
        const h = named(PLUGIN, "a-very-long-account-name");
        const board = await h.page();
        expect(await board.call("account", { spelling: "a-very-long-account-name" })).toEqual({ number: String(long), me: String(long), mine: true });
        expect(await board.call("account", { spelling: "alice" })).toEqual({ number: null, me: String(long), mine: false });
        h.host.end();
    });
});

describe.skipIf(!built)("a plugin's sealed run through the real supervisor.wasm and a real plugin", () => {
    const MODULE = Uint8Array.of(0, 0x61, 0x73, 0x6d, 1, 0, 0, 0);
    const HASH = createHash("sha256").update(MODULE).digest("hex");
    const EVERY_BYTE = Array.from({ length: 256 }, (_, i) => i.toString(16).padStart(2, "0")).join("");
    const sealing = (plugin: string, vault: (request: SealedRunRequest) => AppKeySaid, user = "alice") => {
        const asked: SealedRunRequest[] = [];
        const fetched: string[] = [];
        const h = made(plugin, {
            user,
            appKeys: async (request: AppKeyRequest): Promise<AppKeySaid> => (asked.push(request as SealedRunRequest), vault(request as SealedRunRequest)),
            sealedModule: async (app: string, module: string) => (fetched.push(`${app}/${module}`), MODULE),
        });
        return { ...h, asked, fetched };
    };
    const holdsNothingYet = (answer: AppKeySaid) => (request: SealedRunRequest): AppKeySaid => (request.module ? answer : { ok: false, code: "invalid-input", detail: { reason: "module-needed" } });

    for (const [name, plugin] of [
        ["of contract 6", PLUGIN],
        ["built without streams", PLUGIN_NO_STREAMS],
    ] as const)
        it(`a plugin ${name} has its own app's module run: the vault is asked with the plugin's bytes as they are, and the plugin reads the answer's bytes as they are`, async () => {
            const h = sealing(plugin, holdsNothingYet({ ok: true, value: { result: fromHex(EVERY_BYTE), sealed: [fromHex("01" + "ab".repeat(40)), fromHex(""), fromHex("00ff")] } }));
            const board = await h.page();
            expect(await board.call("sealed", { method: "sum", count: 3, args: "00ff7f80" })).toEqual(["declined 0", `result ${EVERY_BYTE}`, `sealed 01${"ab".repeat(40)}`, "sealed ", "sealed 00ff"]);
            expect(h.fetched).toEqual(["board/amounts"]);
            const request = { op: "ks/sealed-run", app: "board", hash: fromHex(HASH), method: "sum", records: [fromHex("0000ff"), fromHex("0100ff"), fromHex("0200ff")], args: fromHex("00ff7f80") };
            expect(h.asked).toEqual([request, { ...request, module: MODULE }]);
            h.host.end();
        });

    it("the module's own refusal is the plugin's answer, with the module's code; what the vault refuses is the plugin's call's failure, in the host's words", async () => {
        const declines = sealing(PLUGIN, holdsNothingYet({ ok: false, code: "invalid-input", detail: { reason: "module-declined", code: 4 } }));
        expect(await (await declines.page()).call("sealed", { method: "sum", count: 0, args: "" })).toEqual(["declined 4", "result "]);
        declines.host.end();
        const locked = sealing(PLUGIN, () => ({ ok: false, code: "locked" }));
        await expect((await locked.page()).call("sealed", { method: "sum", count: 1, args: "" })).rejects.toThrow(/vault-locked/);
        locked.host.end();
        const changed = sealing(PLUGIN, holdsNothingYet({ ok: false, code: "invalid-input", detail: { reason: "not-sealed-here", index: 1 } }));
        await expect((await changed.page()).call("sealed", { method: "sum", count: 2, args: "" })).rejects.toThrow(/record 1 was not sealed by amounts for this app and account, or was changed/);
        changed.host.end();
    });

    it("a plugin has ANOTHER PACKAGE's module run for its own app, named by the hash of its bytes: the package's site is fetched, the vault is told the plugin's app, and the real broker refuses a hash that is not one", async () => {
        const h = sealing(PLUGIN, holdsNothingYet({ ok: true, value: { result: fromHex("2a"), sealed: [fromHex("00ff")] } }));
        const board = await h.page();
        expect(await board.call("sealed_shared", { hash: HASH, method: "sum", count: 1, args: "07" })).toEqual(["declined 0", "result 2a", "sealed 00ff"]);
        expect(h.fetched).toEqual(["tools/prove"]);
        const request = { op: "ks/sealed-run", app: "board", hash: fromHex(HASH), method: "sum", records: [fromHex("0000ff")], args: fromHex("07") };
        expect(h.asked).toEqual([request, { ...request, module: MODULE }]);
        await expect(board.call("sealed_shared", { hash: "0".repeat(64), method: "sum", count: 0, args: "" })).rejects.toThrow(/tools's sealed module prove is not the build that is named/);
        await expect(board.call("sealed_shared", { hash: HASH.toUpperCase(), method: "sum", count: 0, args: "" })).rejects.toThrow(/the hash is the SHA-256 of the module's bytes: 64 of 0-9 and a-f/);
        expect(h.asked).toHaveLength(2);
        h.host.end();
    });

    it("the real broker refuses what is no sealed run, and a run with nobody signed in, before any host is asked", async () => {
        const h = sealing(PLUGIN, holdsNothingYet({ ok: true, value: { result: fromHex(""), sealed: [] } }));
        await expect((await h.page()).call("sealed", { method: "Sum", count: 0, args: "" })).rejects.toThrow(/a method is 1 to 64 of a-z, 0-9 and `_`, the first a letter/);
        expect([h.asked, h.fetched]).toEqual([[], []]);
        h.host.end();
        const nobody = sealing(PLUGIN, holdsNothingYet({ ok: true, value: { result: fromHex(""), sealed: [] } }), "");
        await expect((await nobody.page()).call("sealed", { method: "sum", count: 0, args: "" })).rejects.toThrow(/not-signed-in/);
        expect([nobody.asked, nobody.fetched]).toEqual([[], []]);
        nobody.host.end();
    });
});

// WHAT A PLUGIN IS HANDED OF ITS OWN ACTIONS' ANSWERS, THROUGH THE SAME TWO REAL MODULES (gofractally/psibase#3303;
// ./answers.ts; host.ts `submit`). The board's `answered(actions, places)` sends that many actions `stamp` of its own
// in one transaction for the page that asks, and says what the library hands it at each of the first `places` places
// (`Applied::answer::<u32>`): the number, `none`, or `error: ` and the library's words.
// REAL HERE, and made by hand nowhere: the `own` the broker writes in its submit (rust/psibase_broker/src/broker.rs,
// `Submit::own`), the host's reading of it and what the host answers (`{ id, block, answers: [hex text] }`), the
// broker's own packing of that answer into `Applied` (rust/psibase_broker/src/wasm.rs, `host_reply`), and the
// plugin's reading of it. STOOD IN FOR: whoever signs and pushes (`submit`), which says what EVERY action of the
// pushed transaction answered, in bytes, as supervisor.ts hands it to the host (`Submitted.answers`).
// NOT SHOWN HERE: an action another app's plugin joined.
describe.skipIf(!built)("what a plugin's own actions answered, through the real supervisor.wasm and a real plugin", () => {
    /** What the first action of a pushed transaction answers here: a number that is another in each of its bytes, so that bytes turned or cut are not it. */
    const NUMBER = 0x01020304;
    /** A u32 as a service packs it: four bytes, the least first. */
    const u32 = (n: number) => Uint8Array.of(n & 0xff, (n >>> 8) & 0xff, (n >>> 16) & 0xff, n >>> 24);
    /** Every action of the pushed transaction answered a u32: the first NUMBER, each next one more. */
    const numbers = (request: SubmitRequest) => request.actions.map((_, place) => u32(NUMBER + place));
    /** A made-up key as this vault answers it: bytes, the first `first` and then `text` filled up to `length`. */
    const keyOf = (first: number, text: string, length: number) => Uint8Array.of(first, ...new TextEncoder().encode(text.padEnd(length, ".")));
    /** The account's first-contact key (65 bytes) and the user's keys in an app (33 and 65): the check compares bytes (host-answers.test.ts). */
    const FIRST = keyOf(3, "first this", 64);
    const PLAIN = keyOf(2, "plain this", 32);
    const EXTENDED = keyOf(3, "extended this", 64);

    /**
     * A host for alice (no node) whose app `board` has the plugin, with the board's own page open.
     * `answers`: what whoever signs and pushes says each action of the pushed transaction answered; undefined: it
     * does not say. `vault`: this browser's vault says the account's keys, so THE HOST'S OWN ACTION (the account's
     * row, `key-roots.publishAccount`) rides the transaction after the plugin's, as in host-answers.test.ts.
     */
    const signedIn = async (answers: (request: SubmitRequest) => Uint8Array[] | undefined, vault = false) => {
        const submitted: SubmitRequest[] = [];
        const got: Payload[] = [];
        /** Looked at again each time the host says something to the page. */
        const looks: (() => void)[] = [];
        const until = <T>(look: () => T | undefined | false) =>
            new Promise<T>((resolve) => {
                const again = () => {
                    const found = look();
                    if (found) resolve(found);
                    else looks.push(again);
                };
                again();
            });
        const { host } = made(PLUGIN, {
            user: "alice",
            tables: createTableStore("alice", memoryBackend()),
            ...(vault
                ? {
                      appKeys: async (request: AppKeyRequest): Promise<AppKeySaid> => {
                          if (request.op === "ks/account-keys") return { ok: true, value: { firstContact: FIRST } };
                          if (request.op === "ks/app-pub") return { ok: true, value: { key: PLAIN } };
                          if (request.op === "ks/app-xpub") return { ok: true, value: { key: EXTENDED } };
                          // (This vault says the keys and no older roots.)
                          return { ok: false, code: "invalid-input" };
                      },
                  }
                : {}),
            submit: async (request: SubmitRequest) => {
                submitted.push({ ...request, actions: request.actions.map((a) => ({ ...a })) });
                const said = answers(request);
                return { block: 12, ...(said ? { answers: said } : {}) };
            },
            headStamp: async () => 12,
            query: async (service: string, _type: string, body: Uint8Array) => {
                const query = new TextDecoder().decode(body);
                const text = (answer: unknown) => new TextEncoder().encode(JSON.stringify(answer));
                // (The key directory has nothing of alice yet: no older roots, no account row.)
                if (service !== "key-roots") throw new Error("refused: the node refused the query (400)");
                if (query.includes("roots(account:")) return text({ data: { roots: { account: "alice", state: "no-roots", roots: null } } });
                return text({ data: { keysOf: [{ account: "alice", state: "no-account", kind: 0, key: "", firstContact: "" }] } });
            },
        } as unknown as Partial<HostDeps>);
        /** THE REAL BROKER'S RECORD `own` in each `submit` it handed this host, as its one packed record says it: read here on the way to the host, which reads the same bytes. */
        const owns: unknown[] = [];
        const inner = host as unknown as { hostCall(call: HostCall): void };
        const hostCall = inner.hostCall.bind(host);
        inner.hostCall = (call) => {
            if (call.method === "submit") owns.push(callOf(call.packed!).submit.own);
            hostCall(call);
        };
        const channel: Channel = channelOf({ app: "board", send: (payload) => (got.push(payload), looks.splice(0).forEach((look) => look())) });
        host.attach(channel);
        await until(() => got.some((p) => p.kind === "state" && p.state.status === "live"));
        let last = 100;
        /** The board's page asks its plugin `answered`: what the plugin said of each place; where the call failed, the reply as it is. */
        const answered = async (actions: number, places: number) => {
            const id = ++last;
            host.call(channel, id, "answered", JSON.stringify({ actions, places }));
            const reply = await until(() => got.find((p): p is Extract<Payload, { kind: "reply" }> => p.kind === "reply" && p.id === id));
            return reply.ok ? (JSON.parse(reply.json) as unknown) : reply;
        };
        /**
         * Each transaction that was handed on to be signed: its actions in order (the board's with their one byte).
         * An action is its two numbers there; each is read here by its numbers (../test/named.ts `writtenWith`).
         */
        const text = writtenWith("publishAccount");
        const pushed = () => submitted.map((request) => request.actions.map((a) => (accountName(a.service) === "board" ? `${text(a)} ${[...a.data]}` : text(a))));
        return { host, owns, pushed, answered };
    };

    it("ONE ACTION OF ITS OWN, WHICH ANSWERED A NUMBER: the page's call is answered with that number; the broker said the action's place, and the transaction handed on is that one action", async () => {
        const h = await signedIn(numbers);
        expect([await h.answered(1, 1), h.owns, h.pushed()]).toEqual([[String(NUMBER)], [[0]], [["board.stamp 0"]]]);
        h.host.end();
    });

    it("WHOEVER PUSHED DID NOT SAY what the actions answered: the plugin is told none, and its call is answered all the same", async () => {
        const h = await signedIn(() => undefined);
        expect([await h.answered(1, 1), h.owns]).toEqual([["none"], [[0]]]);
        h.host.end();
    });

    it("AN ENTRY THAT IS NOT A NUMBER (3 bytes): the plugin is told so of that place in the library's words, reads the next as it is, and its call is answered", async () => {
        const h = await signedIn((request) => request.actions.map((_, place) => (place === 0 ? Uint8Array.of(4, 3, 2) : u32(NUMBER + place))));
        expect(await h.answered(2, 2)).toEqual([expect.stringMatching(/^error: an action's answer could not be read: /), String(NUMBER + 1)]);
        h.host.end();
    });

    it("TWO ACTIONS OF ITS OWN AND THE HOST'S OWN AFTER THEM: the plugin is handed its two, in its order, and nothing at the place after them, though the host's action answered too", async () => {
        const h = await signedIn(numbers, true);
        // (The transaction that was pushed has three actions, and whoever pushed it said what each of the three answered.)
        expect([await h.answered(2, 3), h.owns, h.pushed()]).toEqual([
            [String(NUMBER), String(NUMBER + 1), "error: the transaction has 2 answers of this plugin's actions, and none numbered 2"],
            [[0, 1]],
            [["board.stamp 0", "board.stamp 1", "key-roots.publishAccount"]],
        ]);
        h.host.end();
    });
});

// A SEND THAT CARRIES EVIDENCE, THROUGH THE SAME TWO REAL MODULES (host.ts `verifiers`; ./verifiers.ts; ./transaction.ts
// `packVerifiers`; rust/psibase_broker/src/broker.rs `verifiers_said`). The board's `proved(verify, claim, proof)` sends
// one action `stamp` of its own with ONE piece of evidence, for the page that asks: the claim, which the account
// numbered `verify` checks against the proof.
// REAL HERE, and made by hand nowhere: the broker's wait (it asks this host `verifiers` for the board and hands out
// nothing meanwhile), the host's packed list as the module's own export `set_verifiers` reads it, the record of the
// transaction the broker then hands out, and the broker's refusal of a piece whose verify service the list it was
// handed does not hold. STOOD IN FOR: the chain (the requests of ./verifiers.ts, answered when a test says so), and
// whoever signs and pushes (`submit`).
describe.skipIf(!built)("a plugin's send with evidence and the host's packed list, through the real supervisor.wasm and a real plugin", () => {
    const BOARD = accountNumberFromString("board");
    const VERIFY = accountNumberFromString("verify-brd");
    /** A claim and its proof, in hex as a page writes bytes: no byte of one is a byte of the other, and the claim has a 0 and a 255. */
    const CLAIM = "00ff7f80";
    const PROOF = "c328";
    /** What the board's action answers here: the u32 0x01020304 as a service packs it, and that number as the plugin says it. */
    const ANSWERED = Uint8Array.of(4, 3, 2, 1);
    const NUMBER = String(0x01020304);
    const DELEGATED = { authService: "auth-delg" };
    /**
     * The chain as the list's requests see it (./verifiers.ts): `own` owns the board and installed the one package,
     * whose services are the board and `verify-brd`; who owns `verify-brd` NOW is `keeper`; the board has no validator.
     */
    const chain = (service: string, query: string, keeper: string): unknown => {
        // (The requests that ask of each service of the package at once name them `a0`, `a1`, ...: here there is the one.)
        const each = query.includes("a0:");
        if (service === "accounts") return each ? { a0: DELEGATED } : { getAccount: query.includes("+255") ? null : DELEGATED };
        if (service === "auth-delg") return each ? { a0: { owner: keeper } } : { owner: { owner: "own" } };
        if (service === "packages")
            return { installed: { edges: [{ node: { owner: "own", accounts: ["board", "verify-brd"], services: ["board", "verify-brd"] } }], pageInfo: { hasNextPage: false, endCursor: "" } } };
        throw new Error(`refused: ${service} is not asked for a list`);
    };

    /**
     * A host for alice (no node) whose app `board` has the plugin, with the board's own page open, over the chain of
     * `chain` with `keeper`. THE CHAIN ANSWERS NOTHING until `answers()` is called: each request is noted when it is
     * asked, and waits.
     */
    const proving = async (plugin: string, keeper: string) => {
        const submitted: SubmitRequest[] = [];
        const got: Payload[] = [];
        /** The service each request to the chain was sent to, in order: noted when it is ASKED, answered or not. */
        const asked: string[] = [];
        /** The app of each list the module's own `set_verifiers` was called with, noted when the module has taken it. */
        const handed: string[] = [];
        /** Every host call the real broker handed this host: its name and the app the broker stamped on it. */
        const calls: [string, string][] = [];
        /** THE REAL BROKER'S RECORD of each `submit` among them, as its one packed record says it: the submitting app, each piece (its bytes in hex), and who attached each. */
        const records: unknown[] = [];
        /** Looked at again each time one of the above is noted, and each time the host says something to the page. */
        const looks: (() => void)[] = [];
        const noted = () => looks.splice(0).forEach((look) => look());
        const until = <T>(look: () => T | undefined | false) =>
            new Promise<T>((resolve) => {
                const again = () => {
                    const found = look();
                    if (found) resolve(found);
                    else looks.push(again);
                };
                again();
            });
        let answers!: () => void;
        const answering = new Promise<void>((resolve) => (answers = resolve));
        const { host } = made(plugin, {
            user: "alice",
            submit: async (request: SubmitRequest) => (submitted.push(request), { block: 12, answers: request.actions.map(() => ANSWERED) }),
            query: async (service: string, _type: string, body: Uint8Array) => {
                asked.push(service);
                noted();
                await answering;
                return new TextEncoder().encode(JSON.stringify({ data: chain(service, new TextDecoder().decode(body), keeper) }));
            },
        } as unknown as Partial<HostDeps>);
        const channel: Channel = channelOf({ app: "board", send: (payload) => (got.push(payload), noted()) });
        host.attach(channel);
        await until(() => got.some((p) => p.kind === "state" && p.state.status === "live"));
        const inner = host as unknown as { hostCall(call: HostCall): void; broker: { setVerifiers(app: string, packed: Uint8Array, now: number): unknown } };
        const hostCall = inner.hostCall.bind(host);
        inner.hostCall = (call) => {
            calls.push([call.method, call.app]);
            if (call.method === "submit") {
                const { app, submit } = callOf(call.packed!);
                records.push({ app, evidence: submit.evidence?.map((piece) => [piece.verifyService, Buffer.from(piece.claim).toString("hex"), Buffer.from(piece.proof).toString("hex")]), by: submit.evidenceBy });
            }
            hostCall(call);
        };
        // (The module's own `set_verifiers` is called as the host calls it, with the host's app and the host's bytes. Noted, once the module answered: the app. The bytes are read by the module alone.)
        const setVerifiers = inner.broker.setVerifiers.bind(inner.broker);
        inner.broker.setVerifiers = (app, packed, now) => {
            const outcome = setVerifiers(app, packed, now);
            handed.push(app);
            noted();
            return outcome;
        };
        let last = 100;
        /** The board's page asks its plugin `proved` with the piece that names the account numbered `verify`: the call's number. */
        const proves = (verify: bigint) => {
            const id = ++last;
            host.call(channel, id, "proved", JSON.stringify({ verify: String(verify), claim: CLAIM, proof: PROOF }));
            return id;
        };
        const reply = (id: number) => got.find((p): p is Extract<Payload, { kind: "reply" }> => p.kind === "reply" && p.id === id);
        /** What the page's call is answered AS OF NOW: what the plugin said; where the call failed, the words it failed in; undefined: it still waits. */
        const answered = (id: number) => {
            const answer = reply(id);
            return answer && (answer.ok ? (JSON.parse(answer.json) as unknown) : { failed: answer.message });
        };
        /** The same, once the call is answered. */
        const said = async (id: number) => (await until(() => reply(id)), answered(id));
        return { host, asked, handed, calls, records, submitted, until, answers: () => answers(), proves, reply, answered, said };
    };
    /** The one piece as the broker's record says it, attached by the board. */
    const piece = (verify: bigint) => ({ app: BOARD, evidence: [[verify, CLAIM, PROOF]], by: [BOARD] });

    for (const [name, plugin] of [
        ["of contract 6", PLUGIN],
        ["built without streams", PLUGIN_NO_STREAMS],
    ] as const)
        it(`a plugin ${name}: NOTHING IS HANDED OUT while the host reads the board's list; handed the packed list by the module's own \`set_verifiers\`, the broker hands out the transaction with the piece and who attached it, and the page's call is answered`, async () => {
            const h = await proving(plugin, "own");
            const id = h.proves(VERIFY);
            // The chain is asked (or the call ended with nothing asked): the broker asked for the board's list, and nothing else came of the call.
            await h.until(() => h.asked.length > 0 || h.reply(id));
            expect([h.calls, h.records, h.submitted.length, h.answered(id)]).toEqual([[["verifiers", "board"]], [], 0, undefined]);
            h.answers();
            // The module has taken the list (or the call ended without): in that same turn the broker handed out the transaction.
            await h.until(() => h.handed.length > 0 || h.reply(id));
            expect([h.handed, h.records]).toEqual([["board"], [piece(VERIFY)]]);
            // The check read the list again, the transaction was pushed, and the plugin was handed what its action answered.
            expect([await h.said(id), h.calls]).toEqual([[NUMBER], [["verifiers", "board"], ["submit", "board"]]]);
            h.host.end();
        });

    it("A LIST THAT DOES NOT HOLD THE VERIFY SERVICE: the broker, handed it, refuses the send in its own words and hands out nothing; it keeps the list, so the board's next send, whose piece names the board itself, goes on with the host not asked again", async () => {
        // (`verify-brd` has another owner now than the board's: the chain's list for the board is the board alone.)
        const h = await proving(PLUGIN, "buyer");
        h.answers();
        const refused = h.proves(VERIFY);
        // The module has taken the list: in that same turn the broker refused what waited for it.
        await h.until(() => h.handed.length > 0 || h.reply(refused));
        expect([h.answered(refused), h.handed, h.calls, h.submitted.length]).toEqual([
            { failed: "verify-brd is not a verify service of board's (its own account, its own validator, or one its package installed with it)" },
            ["board"],
            [["verifiers", "board"]],
            0,
        ]);
        expect([await h.said(h.proves(BOARD)), h.calls, h.records]).toEqual([[NUMBER], [["verifiers", "board"], ["submit", "board"]], [piece(BOARD)]]);
        h.host.end();
    });
});

// A SHOW OF STORED ACTIONS THROUGH THE REAL `supervisor.wasm` AND REAL CLIENT PLUGINS, by the module's own entries
// (rust/psibase_broker/src/wasm.rs: the host call `show` handed out packed, `show_taken`, `place_gone`, `call_ticket`,
// `live_ticket`). The board hands the client one stored action of each of three apps (its `shows`): of the board
// itself, whose plugin says what a stored action of its own is (`show_stored`); of the shop, which is the same plugin
// built without that method; and of the desk, which has no plugin here.
describe.skipIf(!built)("a show of stored actions through the real supervisor.wasm and real client plugins", () => {
    const [BOARD, SHOP, DESK, ALICE] = ["board", "shop", "desk", "alice"].map((name) => accountNumberFromString(name));
    const NOT_SHOWN_HERE = "host: show: no stored action is shown to this app under this call";
    const NOT_BY_A_REPLY = "a show is answered by where it was taken (show_taken), not as another host call is";
    /** A broker for nobody whose host adds plugins when it is asked, with the board and the shop started. */
    const started = async () => {
        const broker = await Broker.start(await WebAssembly.compile(readFileSync(SUPERVISOR)), "", "c0ffee", () => undefined);
        broker.loadsPlugins();
        for (const [app, file] of [
            ["board", PLUGIN],
            ["shop", PLUGIN_NO_STREAMS],
        ] as const) {
            broker.addPlugin(app, await startPlugin(app, await compilePlugin(app, readFileSync(file)), () => undefined), Date.now());
            broker.listen(app);
        }
        return broker;
    };
    /** What `out` answers the request `request` (its own, where none is named): each answer's method and its JSON, read. */
    const answers = (out: Outcome, request = out.request) => out.outside.filter((o) => o.inReplyTo === request).map((o) => [o.method, JSON.parse(o.json) as unknown]);
    /** What `out` hands the host to do: each call's method and its JSON. */
    const handed = (out: Outcome) => out.hostCalls.map((call) => [call.method, call.json]);
    /** The board's page has it show one stored action of each of `apps`. */
    const shows = (broker: Broker, apps: bigint[], now: number) => broker.call("board", "shows", JSON.stringify({ services: apps.map(String), sender: String(ALICE) }), now);
    /** A broker where the board showed one stored action of its own and one of the shop's, handed out as the host call `show`. */
    const shown = async () => {
        const broker = await started();
        const now = Date.now();
        const asked = shows(broker, [BOARD, SHOP], now);
        const show = asked.hostCalls.find((call) => call.method === "show");
        return { broker, now, asked, show, tickets: show?.packed ? showOf(show.packed).items.map((item) => item.ticket) : [] };
    };

    it("the show waits for the plugin of the app that is not started, and is then handed out as ONE PACKED RECORD: for each stored action a ticket, the app it belongs to, and whether that app's plugin says what it is", async () => {
        const broker = await started();
        const now = Date.now();
        const asked = shows(broker, [BOARD, SHOP, DESK], now);
        // The desk's plugin is not started: the host is asked for it, and is handed no show while it has not answered.
        const waits = [asked.error, handed(asked), answers(asked)];
        const loaded = broker.pluginLoaded("desk", false, now);
        const show = loaded.hostCalls.find((call) => call.method === "show");
        expect([
            waits,
            loaded.hostCalls.map((call) => call.method),
            show && [show.from, show.root, show.own, show.notification, show.json],
            show?.packed ? showOf(show.packed) : null,
            answers(loaded, asked.request),
        ]).toEqual([
            [null, [["load_plugin", '{"app":"desk"}']], []],
            ["show"],
            ["board", asked.request, true, false, ""],
            {
                root: BigInt(asked.request),
                items: [
                    { ticket: 1n, app: BOARD, says: true },
                    { ticket: 2n, app: SHOP, says: false },
                    { ticket: 3n, app: DESK, says: false },
                ],
            },
            // (The board's `shows` is answered when the host says where the show was taken, and not before.)
            [],
        ]);
    });

    /** The same, and the host said that the show was taken at the place 7: the board's ticket is 1 and the shop's 2. */
    const taken = async () => {
        const { broker, now, show } = await shown();
        if (show) broker.showTaken(show.id, 7, now);
        return { broker, now };
    };
    /** The call that shows, entered for the board's page under `ticket`: its `show_stored`. */
    const entered = (broker: Broker, ticket: bigint, now: number) => broker.callTicket("board", "show_stored", "{}", undefined, ticket, now);

    it("the call that shows one stored action is entered only by an open ticket of its own app: before the host said where the show was taken none is open; then the owning app's plugin is answered that stored action and no host is handed anything; another app's ticket, and a number that is none, are answered the one refusal", async () => {
        const { broker, now, asked, show, tickets } = await shown();
        const early = entered(broker, 1n, now);
        const said = show ? broker.showTaken(show.id, 7, now) : undefined;
        const own = entered(broker, 1n, now);
        // (The shop's ticket, entered for the board's page.)
        const anothers = entered(broker, 2n, now);
        const none = entered(broker, 99n, now);
        expect([tickets, answers(early), said && answers(said, asked.request), answers(own), handed(own), answers(anothers), answers(none)]).toEqual([
            [1n, 2n],
            [["error", NOT_SHOWN_HERE]],
            [["ok", "taken"]],
            [["ok", [`service ${BOARD}`, `method ${methodNumber("stamp")}`, "data 00", `sender ${ALICE}`]]],
            [],
            [["error", NOT_SHOWN_HERE]],
            [["error", NOT_SHOWN_HERE]],
        ]);
    });

    it("the call that shows only reads: the board's own method that sends a transaction, entered under the board's ticket, is refused in the words of a call that shows, and the host is handed no transaction", async () => {
        const { broker, now } = await taken();
        const sends = broker.callTicket("board", "answered", JSON.stringify({ actions: 1, places: 1 }), undefined, 1n, now);
        expect([answers(sends), handed(sends)]).toEqual([[["error", "host: submit: this call may only read: it shows a stored action, and nothing is done from it"]], []]);
    });

    /** What a plugin is told of its host call `name` inside a call that shows: one form, whatever the name. */
    const onlyShows = (name: string) => `host: ${name}: this call may only read: it shows a stored action, and nothing is done from it`;
    /**
     * The board starts A TASK OF ITS OWN, WHICH NAMES NO REQUEST IT SERVES, and the task opens a transaction (the
     * board's `tries_apart` with the host call `tx_open`, which the broker answers itself where it lets it through).
     * `after` says when the task makes the call. Entered under `ticket`; without one, as any call of the board's page.
     * Where the task asks for a pause, the host answers it. What the page is answered; every host call handed out on
     * the way, by name; and, where the call answered before the task was told, what the board kept (its `apart`).
     */
    const apart = (broker: Broker, after: string, now: number, ticket?: bigint) => {
        const args = JSON.stringify({ call: "tx_open", after });
        const asked = ticket === undefined ? broker.call("board", "tries_apart", args, now) : broker.callTicket("board", "tries_apart", args, undefined, ticket, now);
        const pause = asked.hostCalls.find((call) => call.method === "sleep");
        const woke = pause && broker.hostReply(pause.id, "ok", "null", now);
        return {
            said: [...answers(asked), ...(woke ? answers(woke, asked.request) : [])],
            handed: [asked, woke].flatMap((out) => out?.hostCalls.map((call) => call.method) ?? []),
            kept: after.startsWith("reply") ? answers(broker.call("board", "apart", JSON.stringify({ count: 1 }), now)) : null,
        };
    };
    for (const [after, when, pauses, first] of [
        ["", "in the entry that delivers the call", false, false],
        ["sleep", "at the host's answer to a pause it asked for first", true, false],
        ["reply", "once the call is answered, in the same entry", false, true],
        ["reply, then sleep", "at the host's answer to a pause, when the call is over", true, true],
    ] as const)
        it(`A TASK OF THE PLUGIN'S OWN THAT A CALL THAT SHOWS STARTED, which names no request it serves, makes a host call ${when}: it is refused in the words of a call that shows; the same task, started by a call of the page under no ticket, has its call answered`, async () => {
            const [shows, plain] = [await taken(), await taken()];
            /** What comes of it where the task is told `words`. */
            const told = (words: string) => ({ said: [["ok", first ? "started" : words]], handed: pauses ? ["sleep"] : [], kept: first ? [["ok", [words]]] : null });
            expect([apart(shows.broker, after, shows.now, 1n), apart(plain.broker, after, plain.now)]).toEqual([told(onlyShows("tx_open")), told("answered")]);
        });

    it("A HOST CALL BY A NAME THAT IS WRITTEN NOWHERE (no call of the plugin library's), made by the plugin inside a call that shows, is refused in the words of a call that shows, and the host is handed none; made in a call of the page under no ticket, the same call is handed to the host", async () => {
        const [shows, plain] = [await taken(), await taken()];
        const args = JSON.stringify({ call: "a_call_written_nowhere" });
        const under = shows.broker.callTicket("board", "tries", args, undefined, 1n, shows.now);
        const free = plain.broker.call("board", "tries", args, plain.now);
        const names = (out: Outcome) => out.hostCalls.map((call) => call.method);
        expect([answers(under), names(under), answers(free), names(free)]).toEqual([[["ok", onlyShows("a_call_written_nowhere")]], [], [], ["a_call_written_nowhere"]]);
    });

    it("THE NUMBER OF A CALL THAT SHOWS, SAID BY ANOTHER APP'S PAGE IN A CANCEL, ends nothing of it, and the method its answer is read by is not let go of: the call is open still, what its plugin's own task does at a later answer of the host is refused in the words of a call that shows, and the page is answered what its plugin said", async () => {
        const { broker, now } = await taken();
        // (The board's task asks the host for a pause first, so the call is open while the other page speaks.)
        const asked = broker.callTicket("board", "tries_apart", JSON.stringify({ call: "tx_open", after: "sleep" }), undefined, 1n, now);
        const pause = asked.hostCalls.find((call) => call.method === "sleep");
        const anothers = broker.cancel("shop", asked.request, now);
        const woke = pause && broker.hostReply(pause.id, "ok", "null", now);
        expect([answers(asked), [anothers.error, answers(anothers, asked.request)], woke && answers(woke, asked.request)]).toEqual([[], [null, []], [["ok", onlyShows("tx_open")]]]);
    });

    it("THAT A CALL CAME WITH BYTE VALUES BESIDE ITS JSON IS NOT LET GO OF EITHER when another app's page says the call's number in a cancel: its answer comes with what goes beside it still; the same call made with nothing beside its JSON is answered with nothing beside", async () => {
        /**
         * A call that shows, open while its plugin's task waits for a pause, and the shop's page says its number in a
         * cancel meanwhile. `beside`: the call is made as one with byte values (none is given: a call's answer says by
         * what goes beside it whether it is still kept as one made so). The answer's method and whether something
         * goes beside it.
         */
        const ran = async (beside?: { marker: string; bytes: Uint8Array[] }) => {
            const { broker, now } = await taken();
            const asked = broker.callTicket("board", "tries_apart", JSON.stringify({ call: "tx_open", after: "sleep" }), beside, 1n, now);
            const pause = asked.hostCalls.find((call) => call.method === "sleep");
            broker.cancel("shop", asked.request, now);
            const woke = pause && broker.hostReply(pause.id, "ok", "null", now);
            const reply = woke?.outside.find((o) => o.inReplyTo === asked.request);
            return [asked.error, reply?.method, reply && JSON.parse(reply.json), reply?.beside?.bytes];
        };
        expect([await ran({ marker: "0123456789ABCDEF0123456789ABCDEF", bytes: [] }), await ran()]).toEqual([
            [null, "ok", onlyShows("tx_open"), []],
            [null, "ok", onlyShows("tx_open"), undefined],
        ]);
    });

    it("WHETHER ANOTHER APP'S VIEW MAY BE SHOWN FOR A CALL IS NOT LET GO OF EITHER when another app's page says the call's number in a cancel: the shop's plugin, asked by the board's on the way, asks for its view once the cancel was said, and the host is handed it as a call to answer, with the page's call held; where nothing was said of views with the page's call, the host is handed it as a word with no answer to give and the shop's plugin is told at once", async () => {
        /**
         * The board's page has the board's plugin ask the shop's (its `asks`), which asks the host for a pause and
         * then for its own view (`presents_late`); the shop's page says the call's number in a cancel before the pause
         * is answered. `shown`: the host says with the page's call that another app's view can be shown for it. For
         * each `present` this host is handed then, whether it has no answer to give; and what the page is answered.
         */
        const ran = async (shown: boolean) => {
            const broker = await started();
            const now = Date.now();
            const args = JSON.stringify({ app: "shop", request: "r1" });
            const asked = shown ? broker.callShown("board", "asks", args, now) : broker.call("board", "asks", args, now);
            const pause = asked.hostCalls.find((call) => call.method === "sleep");
            broker.cancel("shop", asked.request, now);
            const woke = pause && broker.hostReply(pause.id, "ok", "null", now);
            return [asked.error, woke?.hostCalls.filter((call) => call.method === "present").map((call) => call.notification), woke && answers(woke, asked.request)];
        };
        expect([await ran(true), await ran(false)]).toEqual([
            [null, [false], []],
            [null, [true], [["ok", "host: shop's view is not shown while the user is in board: the request waits in shop, and the caller is told so with its id"]]],
        ]);
    });

    it("the call that shows carries byte values beside its JSON as a call with byte values does: the bytes given come back turned, as bytes", async () => {
        const { broker, now } = await taken();
        const marker = "0123456789ABCDEF0123456789ABCDEF";
        const turned = broker.callTicket("board", "turned", `{"image":"${marker}00000000","name":"me"}`, { marker, bytes: [Uint8Array.of(1, 2, 3)] }, 1n, now);
        const reply = turned.outside.find((o) => o.inReplyTo === turned.request);
        expect([turned.error, reply?.method, reply?.beside?.bytes.map((bytes) => [...bytes])]).toEqual([null, "ok", [[3, 2, 1]]]);
    });

    it("a live query under a ticket: with another app's ticket it ends in the one refusal and the plugin evaluates nothing; with the app's own it is answered", async () => {
        const { broker, now } = await taken();
        const refused = broker.liveTicket("board", QUERY, 2n, now);
        const evaluated = answers(broker.call("board", "evaluated", "{}", now));
        const live = broker.liveTicket("board", QUERY, 1n, now);
        const first = live.outside.find((o) => o.inReplyTo === live.request)?.live;
        expect([answers(refused), evaluated, first && [...first.answer]]).toEqual([[["error", NOT_SHOWN_HERE]], [["ok", 0]], [...answerOf("first")]]);
    });

    it("the place a show was taken at is gone: its tickets end, and the owning app's own ticket, which entered the call before, enters none", async () => {
        const { broker, now } = await taken();
        const before = answers(entered(broker, 1n, now)).map(([method]) => method);
        broker.placeGone(7, now);
        expect([before, answers(entered(broker, 1n, now))]).toEqual([["ok"], [["error", NOT_SHOWN_HERE]]]);
    });

    it("a show is refused by the host in the host's words; an answer to one as another host call is answered is refused, the outcome says so, the plugin is told in words and no ticket opens; an answer that says more is to come is refused the same, and the show is then over: a second answer to it is nothing", async () => {
        const first = await shown();
        const refused = first.broker.hostReply(first.show!.id, "error", JSON.stringify("host: show: the words of a host"), first.now);
        const second = await shown();
        const replied = second.broker.hostReply(second.show!.id, "ok", "null", second.now);
        const under = second.broker.callTicket("board", "show_stored", "{}", undefined, 1n, second.now);
        const third = await shown();
        const more = third.broker.hostReply(third.show!.id, "next", "null", third.now);
        const again = third.broker.hostReply(third.show!.id, "ok", "null", third.now);
        const told = [["ok", `the host answered what is not a result: ${NOT_BY_A_REPLY}`]];
        expect([
            [refused.error, answers(refused, first.asked.request)],
            [replied.error, answers(replied, second.asked.request)],
            answers(under),
            [more.error, answers(more, third.asked.request)],
            [again.error, answers(again, third.asked.request)],
        ]).toEqual([
            [null, [["ok", "host: show: the words of a host"]]],
            [NOT_BY_A_REPLY, told],
            [["error", NOT_SHOWN_HERE]],
            [NOT_BY_A_REPLY, told],
            [null, []],
        ]);
    });

    /** What the outcome of a taking says where it did not stand: one sentence, whatever the number was. */
    const NOT_TAKEN = "no show is handed out under this number: nothing was taken, and no ticket is open";

    it("the host's word that a show was taken, said of a host call that is no show: the taking did not stand and the outcome says so; that call is open for its own answer still", async () => {
        const broker = await started();
        const now = Date.now();
        // The board asks the host what is no show: whether the person's switch is on (its `may`).
        const asked = broker.call("board", "may", "{}", now);
        const background = asked.hostCalls.find((call) => call.method === "background");
        const said = background && broker.showTaken(background.id, 7, now);
        const answered = background && broker.hostReply(background.id, "ok", "true", now);
        expect([said && [said.error, answers(said, asked.request)], answered && answers(answered, asked.request)]).toEqual([
            [NOT_TAKEN, []],
            [["ok", true]],
        ]);
    });

    it("THE OUTCOME OF A TAKING SAYS WHETHER IT STOOD: for a show that is handed out it says nothing and the plugin is answered; a second taking of that show, a number that is no open host call, and a show this host refused before are each said in the one sentence, and nothing is taken: the first taking's ticket enters still, and the show that was refused has none", async () => {
        const first = await shown();
        const stood = first.broker.showTaken(first.show!.id, 7, first.now);
        const again = first.broker.showTaken(first.show!.id, 8, first.now);
        const nobodys = first.broker.showTaken(9999, 7, first.now);
        const second = await shown();
        second.broker.hostReply(second.show!.id, "error", JSON.stringify("host: show: the words of a host"), second.now);
        const over = second.broker.showTaken(second.show!.id, 7, second.now);
        /** Whether the board's ticket of the show enters the call that shows, as of now. */
        const enters = (at: { broker: Broker; now: number }) => answers(entered(at.broker, 1n, at.now)).map(([method]) => method);
        expect([[stood.error, answers(stood, first.asked.request)], again.error, nobodys.error, enters(first), [over.error, answers(over, second.asked.request)], enters(second)]).toEqual([
            [null, [["ok", "taken"]]],
            NOT_TAKEN,
            NOT_TAKEN,
            ["ok"],
            [NOT_TAKEN, []],
            ["error"],
        ]);
    });
});

// A CALL THE DOCK MARKED AS A READ, THROUGH THE SAME TWO REAL MODULES (host.ts `ClientHost.call`, `live`; ./broker.ts
// `callReads`, `liveReads`; rust/psibase_broker/src/show.rs `OnlyReads::Dock`; ../../../DOCK-APPS.md, section 14).
// The dock's page asks the board's plugin for itself on a channel of its own. Which of its calls only read is the
// frame's word (frame.ts `onlyReads`), given to the host here as the frame gives it. THE RULE IS THE BROKER'S: the
// host hands it that word with the call and keeps no rule of its own, so what is refused here is refused by the real
// module, in the module's one form for every name, and this host is handed nothing of it. The board's `tries(call)`
// makes the host call named `call` as a module makes one it knows only by name, and answers what it was told.
describe.skipIf(!built)("a call the dock marked as a read, through the real supervisor.wasm and a real plugin: the rule is the broker's", () => {
    /** What a plugin is answered to its host call `name` inside a call the dock marked: one form, whatever the name. */
    const refused = (name: string) => `host: ${name}: this call may only read: the dock asked for itself, with no press of the person behind it`;
    /** The host calls that sign, use the person's keys, reach an outside host or put something before the person, each by the name a plugin calls it by. */
    const ACTS = ["submit", "outside", "app_publish", "app_decap", "app_sign", "sealed_run", "sealed_run_shared", "vault_status", "vault_xpub", "vault_sign", "vault_names", "vault_ticket", "key_answer", "present", "ask", "background_ask"];
    /** The person's own files: the six calls, none of which this host has. */
    const FILES = ["pick_files", "file_info", "read_file", "save_file", "write_file", "finish_file"];

    /**
     * A host for alice (no node) whose app `board` has the plugin, and THE DOCK'S OWN CHANNEL to it (`dock/board`, as
     * the frame makes it: the dock's, and no page of the board's). Whoever signs and pushes says nothing of what the
     * actions answered.
     */
    const docked = async () => {
        const submitted: SubmitRequest[] = [];
        /** Every host call the real broker handed this host, by name. */
        const handed: string[] = [];
        const got: Payload[] = [];
        /** Looked at again each time this host is handed a call, and each time it says something on the channel. */
        const looks: (() => void)[] = [];
        const noted = () => looks.splice(0).forEach((look) => look());
        const until = <T>(look: () => T | undefined | false) =>
            new Promise<T>((resolve) => {
                const again = () => {
                    const found = look();
                    if (found) resolve(found);
                    else looks.push(again);
                };
                again();
            });
        const { host } = made(PLUGIN, {
            user: "alice",
            tables: createTableStore("alice", memoryBackend()),
            submit: async (request: SubmitRequest) => (submitted.push(request), { block: 12 }),
            headStamp: async () => 12,
            query: async (service: string, _type: string, body: Uint8Array) => {
                const query = new TextDecoder().decode(body);
                const text = (answer: unknown) => new TextEncoder().encode(JSON.stringify(answer));
                // (The key directory has nothing of alice yet: no older roots, no account row.)
                if (service !== "key-roots") throw new Error("refused: the node refused the query (400)");
                if (query.includes("roots(account:")) return text({ data: { roots: { account: "alice", state: "no-roots", roots: null } } });
                return text({ data: { keysOf: [{ account: "alice", state: "no-account", kind: 0, key: "", firstContact: "" }] } });
            },
        } as unknown as Partial<HostDeps>);
        const inner = host as unknown as { hostCall(call: HostCall): void };
        const hostCall = inner.hostCall.bind(host);
        inner.hostCall = (call) => {
            handed.push(call.method);
            hostCall(call);
            noted();
        };
        const channel: Channel = channelOf({ app: "board", shell: "home", send: (payload) => (got.push(payload), noted()) });
        host.attach(channel);
        await until(() => got.some((p) => p.kind === "state" && p.state.status === "live"));
        let last = 100;
        const reply = (id: number) => got.find((p): p is Extract<Payload, { kind: "reply" }> => p.kind === "reply" && p.id === id);
        /** What the call `id` is answered as of now: what the plugin said; where the call failed, the words it failed in; undefined: it waits still. */
        const said = (id: number) => {
            const answer = reply(id);
            return answer && (answer.ok ? (JSON.parse(answer.json) as unknown) : { failed: answer.message });
        };
        /**
         * The dock calls the board's `method` on its own channel. `reads`: as the frame marks a call that only reads;
         * without it a press of the person is behind the call. The call's number.
         */
        const calls = (method: string, args: object, reads?: true) => {
            const id = ++last;
            host.call(channel, id, method, JSON.stringify(args), undefined, reads);
            return id;
        };
        /** The same, once it is answered: what it is answered. */
        const call = async (method: string, args: object, reads?: true) => {
            const id = calls(method, args, reads);
            await until(() => reply(id));
            return said(id);
        };
        /**
         * The board's plugin makes the host call `name` INSIDE A CALL THE DOCK MARKED: what the plugin was told of it
         * (the board's own answer), and each call by that name this host was handed. Waited for: the answer, or that
         * hand-over (a host that is handed a call may keep the plugin waiting for the person).
         */
        const marked = async (name: string) => {
            const id = calls("tries", { call: name }, true);
            await until(() => reply(id) || handed.includes(name));
            return [said(id), handed.filter((one) => one === name)];
        };
        /** The same host call inside a call that a press of the person is behind: what the plugin was told of it. */
        const pressed = (name: string) => call("tries", { call: name });
        /** The answer numbered `nth` (from 0) of the live query `id`, as text; where the query ended instead, the words it ended in. */
        const live = async (id: number, nth: number) => {
            const said = await until(() => got.filter((p): p is Extract<Payload, { kind: "live" | "live-end" }> => (p.kind === "live" || p.kind === "live-end") && p.id === id)[nth]);
            return said.kind === "live" ? new TextDecoder().decode(said.answer) : { ended: said.message };
        };
        return { host, channel, submitted, handed, until, reply, call, marked, pressed, live };
    };

    for (const name of ACTS)
        it(`${name}, made by the plugin inside a call the dock marked, is refused by the broker in the mark's words, and this host is handed no such call`, async () => {
            const h = await docked();
            expect(await h.marked(name)).toEqual([refused(name), []]);
            h.host.end();
        });

    it("A TRANSACTION: the board's own method that sends one, asked by the dock for itself, fails in the mark's words after the name of the plugin's own call, and nothing is handed on to be signed; the same call with a press of the person behind it is signed and answered", async () => {
        const h = await docked();
        const read = [await h.call("answered", { actions: 1, places: 1 }, true), h.handed.filter((one) => one === "submit"), h.submitted.length];
        const press = [await h.call("answered", { actions: 1, places: 1 }), h.handed.filter((one) => one === "submit"), h.submitted.length];
        expect([read, press]).toEqual([
            [{ failed: refused("submit") }, [], 0],
            [["none"], ["submit"], 1],
        ]);
        h.host.end();
    });

    it("A TRANSACTION BUILT IN PIECES is refused at its first piece, by that piece's name, inside a call the dock marked; with a press behind the call the piece is taken", async () => {
        const h = await docked();
        expect([await h.marked("tx_open"), await h.pressed("tx_open")]).toEqual([[refused("tx_open"), []], "answered"]);
        h.host.end();
    });

    it("AN APP'S DATA IS NEITHER SEALED NOR OPENED inside a call the dock marked: each of the two calls is refused by the broker in the mark's words, before anything of it is read, and this host is handed none; with a press behind the call the broker reads the call and says what its arguments lack", async () => {
        const h = await docked();
        const names = ["app_seal", "app_open"];
        // (The board's `tries` makes each with a body of no bytes: no name, and nothing to seal or to open.)
        const read = [await h.marked(names[0]), await h.marked(names[1])];
        const press = [await h.pressed(names[0]), await h.pressed(names[1]), h.handed.filter((one) => names.includes(one))];
        expect([read, press]).toEqual([
            names.map((name) => [refused(name), []]),
            [...names.map((name) => `host: ${name}: bad arguments: pssz: record header truncated`), []],
        ]);
        h.host.end();
    });

    // A TASK OF THE PLUGIN'S OWN, WHICH NAMES NO REQUEST IT SERVES (the board's `tries_apart`: the task opens a
    // transaction, the host call `tx_open`; `after` says when). What the call the dock marked started is held as that
    // call is, whenever the task acts: also once the call is answered, and at the answer to a pause this host gave it.
    for (const [after, when, first] of [
        ["", "in the entry that delivers the call", false],
        ["sleep", "at the host's answer to a pause it asked for first", false],
        ["reply", "once the call is answered, in the same entry", true],
        ["reply, then sleep", "at the host's answer to a pause, when the call is over", true],
    ] as const)
        it(`A TASK OF THE PLUGIN'S OWN THAT A CALL THE DOCK MARKED STARTED, which names no request it serves, makes a host call ${when}: it is refused in the mark's words; the same task, started by a call with a press of the person behind it, has its call answered`, async () => {
            /** The call that starts the task, marked or with a press: what it is answered and, where it answered before the task was told, what the board kept (its `apart`). */
            const ran = async (reads?: true) => {
                const h = await docked();
                const said = await h.call("tries_apart", { call: "tx_open", after }, reads);
                const told = first ? [said, await h.call("apart", { count: 1 })] : [said];
                h.host.end();
                return told;
            };
            /** What comes of it where the task is told `words`. */
            const told = (words: string) => (first ? ["started", [words]] : [words]);
            expect([await ran(true), await ran()]).toEqual([told(refused("tx_open")), told("answered")]);
        });

    it("A HOST CALL BY A NAME THAT IS WRITTEN NOWHERE (no call of the plugin library's): inside a call the dock marked the plugin is answered the mark's words and this host is handed none; with a press behind the call it is handed to this host, which answers, as ever, that it has no such method", async () => {
        const h = await docked();
        const name = "a_call_written_nowhere";
        const read = await h.marked(name);
        const press = [await h.pressed(name), h.handed.filter((one) => one === name)];
        expect([read, press]).toEqual([
            [refused(name), []],
            [`host: host has no method \`${name}\``, [name]],
        ]);
        h.host.end();
    });

    it("THE SIX CALLS OF THE PERSON'S OWN FILES, which this host does not have: inside a call the dock marked each is answered the mark's words and this host is handed none; with a press behind the call each is handed to this host and answered, as ever, that there is no such method", async () => {
        const h = await docked();
        // (The board's `files` makes the six as the library makes them, with arguments a host can read, and says of each what it was told.)
        const read = [await h.call("files", {}, true), h.handed.filter((one) => FILES.includes(one))];
        const press = [await h.call("files", {}), h.handed.filter((one) => FILES.includes(one))];
        expect([read, press]).toEqual([
            [FILES.map(refused), []],
            [FILES.map((name) => `no such method: ${name}`), FILES],
        ]);
        h.host.end();
    });

    it("A LIVE QUERY the dock marked: the host call the plugin makes while it evaluates is refused in the mark's words, at its first answer and at a later one, for as long as the query is open; the same query not marked is not", async () => {
        const h = await docked();
        const query = new TextEncoder().encode("try submit");
        h.host.live(h.channel, 1, query, true);
        const first = await h.live(1, 0);
        // What the board reads changes: the query is evaluated again, and the call the plugin makes then is refused as the first was.
        await h.call("write", { text: "second" });
        const later = await h.live(1, 1);
        h.host.live(h.channel, 2, query);
        expect([first, later, await h.live(2, 0)]).toEqual([`${refused("submit")}first`, `${refused("submit")}second`, "submit: bad arguments: pssz: record header truncatedsecond"]);
        h.host.end();
    });

    it("A CALL WITH BYTE VALUES that the dock marked: the bytes given come back turned, as bytes; and the board's method that takes bytes and sends a transaction is refused as any marked call is, with nothing handed on to be signed", async () => {
        const { packBeside, unpackBeside } = await import("@psibase/common-lib/messaging");
        const h = await docked();
        /** The dock's marked call of `method` with byte values, as its library makes it: what it is answered, its bytes read back. */
        const reads = async (id: number, method: string, args: object) => {
            const packed = packBeside(args);
            h.host.call(h.channel, id, method, packed.json, packed.beside, true);
            const reply = await h.until(() => h.reply(id));
            return reply.ok ? (reply.beside ? unpackBeside(reply.json, reply.beside) : (JSON.parse(reply.json) as unknown)) : { failed: reply.message };
        };
        const turned = await reads(1, "turned", { image: Uint8Array.of(1, 2, 3), name: "me" });
        const proved = await reads(2, "proved", { verify: String(accountNumberFromString("board")), claim: Uint8Array.of(4, 5), proof: Uint8Array.of(6) });
        // (`submit_with`: the library's own call for a transaction that carries evidence. The name before the words is the call the plugin made.)
        expect([turned, proved, h.handed.filter((one) => one === "submit" || one === "verifiers"), h.submitted.length]).toEqual([
            { name: "me", count: 3, image: Uint8Array.of(3, 2, 1) },
            { failed: refused("submit_with") },
            [],
            0,
        ]);
        h.host.end();
    });
});

// A SHOW OF STORED ACTIONS AT THIS HOST (host.ts `showCall`, `Channel.ticket`; ./show.ts), with the real broker and
// real plugins, as a page's frame drives it. The broker hands this host the show as one packed record; this host
// says it to the dock on the channel of the page that asked, and answers the broker where it was taken. A frame that
// shows one of the stored actions has a channel that holds its ticket, and everything on it enters by that ticket.
describe.skipIf(!built)("a show of stored actions at this host, through the real supervisor.wasm and real plugins: the dock is told, and a frame that shows one enters by its ticket", () => {
    const [BOARD, SHOP, ALICE] = ["board", "shop", "alice"].map((name) => accountNumberFromString(name));
    const ONLY_INSIDE_HOME = "host: show: stored actions are shown only for an app that is open inside Home";
    const NOT_SHOWN_HERE = "host: show: no stored action is shown to this app under this call";
    /** What the owning app's plugin says the stored action numbered `n` (from 0) of a show is, where it is `service`'s. */
    const stored = (service: bigint, n: number) => [`service ${service}`, `method ${methodNumber("stamp")}`, `data 0${n}`, `sender ${ALICE}`];
    type Page = { channel: Channel; got: Payload[] };

    /**
     * A host for nobody (no node) whose apps `board` and `shop` have the plugin. `handing`: what this host is handed
     * in the place of a show the real broker hands it (none: the show itself).
     */
    const hosted = async (handing: (show: HostCall) => HostCall = (show) => show) => {
        /** Every host call the real broker handed this host. */
        const handed: HostCall[] = [];
        /** Looked at again each time this host is handed a call, and each time it says something on a channel. */
        const looks: (() => void)[] = [];
        const noted = () => looks.splice(0).forEach((look) => look());
        const until = <T>(look: () => T | undefined | false) =>
            new Promise<T>((resolve) => {
                const again = () => {
                    const found = look();
                    if (found) resolve(found);
                    else looks.push(again);
                };
                again();
            });
        const { host } = made(PLUGIN, {
            loadPlugin: async (app: string) => (app === "board" || app === "shop" ? WebAssembly.compile(readFileSync(PLUGIN)) : undefined),
        } as Partial<HostDeps>);
        const inner = host as unknown as { hostCall(call: HostCall): void };
        const hostCall = inner.hostCall.bind(host);
        inner.hostCall = (call) => {
            handed.push(call);
            hostCall(call.method === "show" ? handing(call) : call);
            noted();
        };
        /** A channel as a frame makes it (the board's, where no app is said), attached and served. */
        const attached = async (more: Partial<Channel> = {}): Promise<Page> => {
            const got: Payload[] = [];
            const channel = channelOf({ app: "board", ...more, send: (payload) => (got.push(payload), noted()) });
            host.attach(channel);
            await until(() => got.some((p) => p.kind === "state" && p.state.status === "live"));
            return { channel, got };
        };
        let last = 100;
        /** `page` calls its app's plugin: what it is answered, or the words the call failed in. `reads`: the frame's word for a call on a channel of the dock's that is no page. */
        const call = async (page: Page, method: string, args: object = {}, reads?: true) => {
            const id = ++last;
            host.call(page.channel, id, method, JSON.stringify(args), undefined, reads);
            const reply = await until(() => page.got.find((p): p is Extract<Payload, { kind: "reply" }> => p.kind === "reply" && p.id === id));
            return reply.ok ? (JSON.parse(reply.json) as unknown) : { failed: reply.message };
        };
        /** `page` has its plugin show one stored action of each of `apps`: what the plugin was told of it. */
        const shows = (page: Page, apps: bigint[]) => call(page, "shows", { services: apps.map(String), sender: String(ALICE) });
        /** The channel of a frame of `app` that shows the stored action of `ticket`, as the dock names it: with this host's number (`made`: 1), which the show was told with. */
        const frame = (ticket: bigint, app = "board") => attached({ app, shell: "home", ticket, session: 1 });
        /** Such a frame's page asks its plugin what the stored action is: what it is answered. */
        const asks = (frame: Page) => call(frame, "show_stored", {}, true);
        /** The shows the dock was told on `page`'s channel: for each, this host's number and the record's bytes in hex. */
        const told = (page: Page) => page.got.filter((p): p is Extract<Payload, { kind: "dock-show" }> => p.kind === "dock-show").map((p) => [p.session, toHex(p.show)]);
        /** The records of the shows this host was handed, each as its bytes in hex. */
        const records = () => handed.filter((one) => one.method === "show").map((one) => (one.packed ? toHex(one.packed) : ""));
        return { host, handed, until, attached, call, shows, frame, asks, told, records };
    };

    it("A SHOW IS TOLD TO THE DOCK ON THE CHANNEL OF THE PAGE THAT ASKED AND ON NO OTHER, as the bytes the broker packed: not on another page of the app that the dock carries, not on the dock's own channel to the app's plugin, not on a page at the app's own address; and the plugin is told that it was taken", async () => {
        const h = await hosted();
        const asking = await h.attached({ shell: "home", page: true });
        const others = [await h.attached({ shell: "home", page: true }), await h.attached({ shell: "home" }), await h.attached({ page: true })];
        const said = await h.shows(asking, [BOARD, SHOP]);
        expect([said, h.records().length, h.told(asking), others.map(h.told), h.records().map((packed) => showOf(fromHex(packed)).items)]).toEqual([
            "taken",
            1,
            [[1, h.records()[0]]],
            [[], [], []],
            [
                [
                    { ticket: 1n, app: BOARD, says: true },
                    { ticket: 2n, app: SHOP, says: true },
                ],
            ],
        ]);
        h.host.end();
    });

    it("A SHOW IS TAKEN ONLY FOR A PAGE THE DOCK CARRIES: asked by a page at the app's own address, and by the dock's own channel to the app's plugin with a press of the person behind the call, it is refused to the plugin in words, the dock is told nothing on any channel, and no ticket opens", async () => {
        const h = await hosted();
        const [own, docks, carried] = [await h.attached({ page: true }), await h.attached({ shell: "home" }), await h.attached({ shell: "home", page: true })];
        const refused = [await h.shows(own, [BOARD]), await h.shows(docks, [BOARD])];
        const frames = [await h.asks(await h.frame(1n)), await h.asks(await h.frame(2n))];
        expect([refused, h.records().length, [own, docks, carried].map(h.told), frames]).toEqual([
            [ONLY_INSIDE_HOME, ONLY_INSIDE_HOME],
            2,
            [[], [], []],
            [{ failed: NOT_SHOWN_HERE }, { failed: NOT_SHOWN_HERE }],
        ]);
        h.host.end();
    });

    it("A SHOW MADE WHILE A LIVE QUERY IS EVALUATED IS REFUSED BEFORE ANYTHING OF IT IS READ, AND THE SAME ONE MADE IN A CALL IS READ: the plugin that makes the host call `show` while it evaluates a live query of a page the dock carries is refused by the broker in words; the same host call made in a call of that page passes that check and is read, and is refused for what it holds (no bytes, which read as no show), so no show is taken here; this host is handed no show", async () => {
        const h = await hosted();
        const page = await h.attached({ shell: "home", page: true });
        // (The board's live query that begins `try `: answered what the host call the rest names was told, then the board's text. Its `tries`: the same host call, with nothing in it, in a call.)
        h.host.live(page.channel, 1, new TextEncoder().encode("try show"));
        const first = await h.until(() => page.got.find((p): p is Extract<Payload, { kind: "live" | "live-end" }> => p.kind === "live" || p.kind === "live-end"));
        const inTheQuery = first.kind === "live" ? new TextDecoder().decode(first.answer) : { ended: first.message };
        const inACall = await h.call(page, "tries", { call: "show" });
        expect([inTheQuery, inACall, h.records().length]).toEqual(["host: show: stored actions are shown for a call the app's own page madefirst", "host: show: unreadable arguments", 0]);
        h.host.end();
    });

    it("A SHOW WHOSE RECORD THIS HOST CANNOT READ IS REFUSED, as any call's arguments that do not read are, and the dock is told nothing: a show with no packed record, and one whose bytes are no such record", async () => {
        const seen: unknown[] = [];
        for (const packed of [null, Uint8Array.of(1, 2, 3)]) {
            const h = await hosted((show) => ({ ...show, packed }));
            const asking = await h.attached({ shell: "home", page: true });
            seen.push([await h.shows(asking, [BOARD]), h.records().length, h.told(asking)]);
            h.host.end();
        }
        expect(seen).toEqual([
            ["host: show: unreadable arguments", 1, []],
            ["host: show: unreadable arguments", 1, []],
        ]);
    });

    it("A SHOW THAT NOBODY WAITS FOR IS TOLD TO NOBODY (the broker hands out none): handed to this host as a word with no answer to give, it is not said to the dock on the channel of the page that asked", async () => {
        const h = await hosted((show) => ({ ...show, notification: true }));
        const asking = await h.attached({ shell: "home", page: true });
        h.host.call(asking.channel, 1, "shows", JSON.stringify({ services: [String(BOARD)], sender: String(ALICE) }));
        await h.until(() => h.handed.some((one) => one.method === "show"));
        expect([h.records().length, h.told(asking)]).toEqual([1, []]);
        h.host.end();
    });

    it("A SHOW WHOSE PAGE IS GONE WHEN IT COMES IS TAKEN FOR NOBODY: the page's channel went while its plugin served the call; nothing is said on it or on another page's of the app, and no ticket opens", async () => {
        const gone: Page[] = [];
        const h = await hosted((show) => (gone.forEach((page) => h.host.detach(page.channel)), show));
        const [asking, other] = [await h.attached({ shell: "home", page: true }), await h.attached({ shell: "home", page: true })];
        gone.push(asking);
        h.host.call(asking.channel, 1, "shows", JSON.stringify({ services: [String(BOARD)], sender: String(ALICE) }));
        await h.until(() => h.handed.some((one) => one.method === "show"));
        expect([h.records().length, h.told(asking), h.told(other), await h.asks(await h.frame(1n))]).toEqual([1, [], [], { failed: NOT_SHOWN_HERE }]);
        h.host.end();
    });

    it("A FRAME THAT SHOWS ONE STORED ACTION ENTERS BY ITS TICKET: each owning app's plugin is answered its own stored action of the show; a frame with another app's ticket, and one with a number that is no ticket, are answered the one refusal; and what would sign is refused in the words of a call that shows, with no transaction handed to this host", async () => {
        const h = await hosted();
        const asking = await h.attached({ shell: "home", page: true });
        const said = await h.shows(asking, [BOARD, SHOP]);
        const [boards, shops, anothers, nobodys] = [await h.frame(1n), await h.frame(2n, "shop"), await h.frame(2n), await h.frame(99n)];
        const answers = [await h.asks(boards), await h.asks(shops), await h.asks(anothers), await h.asks(nobodys)];
        const sends = await h.call(boards, "answered", { actions: 1, places: 1 }, true);
        expect([said, answers, sends, h.handed.filter((one) => one.method === "submit").length]).toEqual([
            "taken",
            [stored(BOARD, 0), stored(SHOP, 1), { failed: NOT_SHOWN_HERE }, { failed: NOT_SHOWN_HERE }],
            { failed: "host: submit: this call may only read: it shows a stored action, and nothing is done from it" },
            0,
        ]);
        h.host.end();
    });

    it("A LIVE QUERY OF SUCH A FRAME ENTERS BY THE TICKET TOO: with the app's own ticket it is answered, and with another app's it ends in the one refusal", async () => {
        const h = await hosted();
        const asking = await h.attached({ shell: "home", page: true });
        const said = await h.shows(asking, [BOARD, SHOP]);
        const [own, anothers] = [await h.frame(1n), await h.frame(2n)];
        /** The first thing `frame` is said of its live query: its answer's bytes, or the words it ended in. */
        const lived = async (frame: Page) => {
            h.host.live(frame.channel, 1, QUERY, true);
            const first = await h.until(() => frame.got.find((p): p is Extract<Payload, { kind: "live" | "live-end" }> => p.kind === "live" || p.kind === "live-end"));
            return first.kind === "live" ? [...first.answer] : { ended: first.message };
        };
        expect([said, await lived(own), await lived(anothers)]).toEqual(["taken", [...answerOf("first")], { ended: NOT_SHOWN_HERE }]);
        h.host.end();
    });

    // WHATEVER THE FRAME SAYS OF A CALL (frame.ts `onlyReads`): the two cases above ask with the frame's word that the
    // call only reads, which the frame leaves out for a call said to have a press of the person behind it. The ticket
    // is the channel's, and does not wait for that word: what such a channel asks without it is entered under the
    // ticket all the same, and held to what a call that shows may do.
    const ONLY_SHOWS = "host: tx_open: this call may only read: it shows a stored action, and nothing is done from it";

    it("A CALL ON SUCH A FRAME'S CHANNEL THAT THE FRAME DID NOT SAY ONLY READS ENTERS BY THE TICKET ALL THE SAME: with the app's own ticket its plugin is answered the stored action, and what would open a transaction is refused in the words of a call that shows; with another app's ticket the call is answered the one refusal", async () => {
        const h = await hosted();
        const asking = await h.attached({ shell: "home", page: true });
        const said = await h.shows(asking, [BOARD, SHOP]);
        const [own, anothers] = [await h.frame(1n), await h.frame(2n)];
        // (The board's `tries`: its plugin makes the host call named, and says what it was told.)
        expect([said, await h.call(own, "show_stored"), await h.call(own, "tries", { call: "tx_open" }), await h.call(anothers, "show_stored")]).toEqual([
            "taken",
            stored(BOARD, 0),
            ONLY_SHOWS,
            { failed: NOT_SHOWN_HERE },
        ]);
        h.host.end();
    });

    it("A LIVE QUERY ON SUCH A FRAME'S CHANNEL THAT THE FRAME DID NOT SAY ONLY READS ENTERS BY THE TICKET ALL THE SAME: with the app's own ticket, what would open a transaction while the plugin evaluates is refused in the words of a call that shows; with another app's ticket the query ends in the one refusal", async () => {
        const h = await hosted();
        const asking = await h.attached({ shell: "home", page: true });
        const said = await h.shows(asking, [BOARD, SHOP]);
        const [own, anothers] = [await h.frame(1n), await h.frame(2n)];
        /** The first thing `frame` is said of its live query, asked with no word of the frame's: its answer as text, or the words it ended in. */
        const lived = async (frame: Page) => {
            // (The board's live query that begins `try `: answered what the host call the rest names was told, then the board's text.)
            h.host.live(frame.channel, 1, new TextEncoder().encode("try tx_open"));
            const first = await h.until(() => frame.got.find((p): p is Extract<Payload, { kind: "live" | "live-end" }> => p.kind === "live" || p.kind === "live-end"));
            return first.kind === "live" ? new TextDecoder().decode(first.answer) : { ended: first.message };
        };
        expect([said, await lived(own), await lived(anothers)]).toEqual(["taken", `${ONLY_SHOWS}first`, { ended: NOT_SHOWN_HERE }]);
        h.host.end();
    });

    it("EACH PAGE IS ONE PLACE TO THE BROKER: a page's next show ends its show before, another page's show does not, and when a page's channel is detached the broker is told and what that page had shown ends", async () => {
        const h = await hosted();
        const [first, second] = [await h.attached({ shell: "home", page: true }), await h.attached({ shell: "home", page: true })];
        // (The first page's show has the ticket 1, the second page's 2, and the first page's next show 3.)
        const said = [await h.shows(first, [BOARD]), await h.shows(second, [BOARD])];
        const frames = [await h.frame(1n), await h.frame(2n), await h.frame(3n)];
        /** Which of the three tickets a frame enters by as of now. */
        const open = async () => {
            const entered: boolean[] = [];
            for (const frame of frames) entered.push(Array.isArray(await h.asks(frame)));
            return entered;
        };
        const both = await open();
        said.push(await h.shows(first, [BOARD]));
        const afterItsNext = await open();
        h.host.detach(second.channel);
        expect([said, both, afterItsNext, await open()]).toEqual([
            ["taken", "taken", "taken"],
            [true, true, false],
            [false, true, true],
            [false, false, true],
        ]);
        h.host.end();
    });
});
