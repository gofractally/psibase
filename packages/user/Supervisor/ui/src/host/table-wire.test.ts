// @vitest-environment node
// A PLUGIN'S TABLE CALL BETWEEN THE BROKER AND THE TABLE STORE, PACKED (table-wire.ts):
//   - the records themselves, held to their Rust declarations by bytes, from two files that are read, not copied. In
//     both, bytes are lower-case hex, and EVERY ROW A SECTION HAS IS WALKED:
//       a get, a group of writes and their answers: rust/psibase_broker/tests/data/packed-tables.json, which the
//       broker's own test writes from the plugin library's types and holds to them;
//       a scan, its page and its answer, and the two figures a page is bounded by:
//       rust/psibase_client_plugin/tests/data/packed-scan.json, the plugin library's own cases (a number is text there);
//   - the reader of a call, on a store in memory that notes what it is asked;
//   - the host's own rows, which no app's table call names, over the store as the host has it;
//   - the host's own road for a table call (host.ts `tableCall`), with a broker that is a stand-in;
//   - the start of a host on a broker that takes no packed answer to a table call (broker.ts).
// (What the broker's module really hands out and takes: live-wasm.test.ts, where it is built.)
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";

import { accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import type { AppKeySaid } from "./app-keys";
import { BROKER_WITHOUT_TABLES, Broker, type Outcome } from "./broker";
import { ClientHost, type HostDeps, fromHex, toHex, validApp } from "./host";
import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import { MARKS_TABLE, markBytes, markKey } from "./publications";
import { rootsDoors } from "./publish-roots-doors";
import { HOST_OWN_APP } from "./storage-keys";
import { MAX_KEY, type TableMethod, tableRequest, tableWire } from "./table-wire";
import { type Connection, MAX_PAGE, type Page, type TableStore, type Write, createTableStore, indexedDbBackend, memoryBackend } from "./tables";

type Hex = string;
/** The two calls the broker's file states. */
type Stated = "table_get" | "table_apply";
type CallCase = { name: string; method: Stated; packed: Hex } & Partial<{
    table: string;
    key: Hex;
    writes: { table: string; key: Hex; value: Hex | null; check: boolean; expect: Hex | null }[];
}>;
type AnswerCase = { name: string; method: Stated; failed: boolean; packed: Hex } & Partial<{ row: Hex | null; applied: boolean; words: string }>;
type PageCase = { name: string; first: string | null; after: Hex | null; last: string | null; before: Hex | null; packed: Hex; refused?: string };
type ConnectionCase = {
    name: string;
    edges: { node: Hex; cursor: Hex }[];
    hasNextPage: boolean;
    hasPreviousPage: boolean;
    startCursor: Hex | null;
    endCursor: Hex | null;
    block: string;
    packed: Hex;
};
type ScanCases = { bounds: { maxKey: string; maxPage: string }; pages: PageCase[]; call: { table: string; page: string; body: Hex }; connections: ConnectionCase[] };

const ROOT = resolve(import.meta.dirname, "../../../../../..");
const { calls: CALLS, answers: ANSWERS } = JSON.parse(readFileSync(`${ROOT}/rust/psibase_broker/tests/data/packed-tables.json`, "utf8")) as { calls: CallCase[]; answers: AnswerCase[] };
const SCAN = JSON.parse(readFileSync(`${ROOT}/rust/psibase_client_plugin/tests/data/packed-scan.json`, "utf8")) as ScanCases;

type Codec = { decode(packed: Uint8Array): unknown; encode(value: never): Uint8Array };
const bytes = (...n: number[]) => new Uint8Array(n);
const orNull = (hex: Hex | null) => (hex === null ? null : fromHex(hex));

/** The codec a case's call is read by, and what the case says the call holds. */
const callCodec = (c: CallCase): Codec => ({ table_get: tableWire.get, table_apply: tableWire.apply })[c.method];
const callStated = (c: CallCase): unknown =>
    c.method === "table_get"
        ? { table: c.table, key: fromHex(c.key!) }
        : { writes: c.writes!.map((w) => ({ table: w.table, key: fromHex(w.key), value: orNull(w.value), check: w.check, expect: orNull(w.expect) })) };
/** The codec a case's answer is written by, and what the case says the answer holds. */
const answerCodec = (a: AnswerCase): Codec => (a.failed ? tableWire.words : { table_get: tableWire.row, table_apply: tableWire.applied }[a.method]);
const answerStated = (a: AnswerCase): unknown => (a.failed ? a.words : a.method === "table_get" ? orNull(a.row!) : a.applied);

describe("the packed records of a get and of a group of writes, held to the broker's cases", () => {
    it("each call a host is handed reads as the members its case states, and those members pack to the very bytes", () => {
        expect([CALLS.length, CALLS.map((c) => [c.name, callCodec(c).decode(fromHex(c.packed)), toHex(callCodec(c).encode(callStated(c) as never))])]).toEqual([
            4,
            CALLS.map((c) => [c.name, callStated(c), c.packed]),
        ]);
    });

    it("each answer a host hands back packs to the very bytes of its case, and those bytes read as what the case states", () => {
        expect([ANSWERS.length, ANSWERS.map((a) => [a.name, toHex(answerCodec(a).encode(answerStated(a) as never)), answerCodec(a).decode(fromHex(a.packed))])]).toEqual([
            6,
            ANSWERS.map((a) => [a.name, a.packed, answerStated(a)]),
        ]);
    });
});

/** A number the library's file states (as text), or none. */
const count = (text: string | null) => (text === null ? null : Number(text));
/** What a case of the library's says its page holds, and its answer. */
const pageStated = (p: PageCase): Page => ({ first: count(p.first), after: orNull(p.after), last: count(p.last), before: orNull(p.before) });
const connectionStated = (c: ConnectionCase): Connection => ({
    edges: c.edges.map((e) => ({ node: fromHex(e.node), cursor: fromHex(e.cursor) })),
    pageInfo: { hasNextPage: c.hasNextPage, hasPreviousPage: c.hasPreviousPage, startCursor: orNull(c.startCursor), endCursor: orNull(c.endCursor) },
    block: Number(c.block),
});
/** The library's words for a key over a key's most: of its cases, those a page with such a key is refused in. */
const KEY_OVER_THE_MOST = `a table's key is at most ${MAX_KEY} bytes`;
const keyOverTheMost = (p: PageCase) => p.refused === KEY_OVER_THE_MOST;
const UNREAD = "does not read";
const readOr = (type: Codec, packed: Hex): unknown => {
    try {
        return type.decode(fromHex(packed));
    } catch {
        return UNREAD;
    }
};

describe("the packed records of a scan, held to the plugin library's cases", () => {
    it("the most bytes of a key and the most rows of a page are the library's figures", () => {
        expect([String(MAX_KEY), String(MAX_PAGE)]).toEqual([SCAN.bounds.maxKey, SCAN.bounds.maxPage]);
    });

    it("each page's members pack to the very bytes of its case, and those bytes read as the members; a page with a key one byte over the most does not read", () => {
        expect([
            SCAN.pages.length,
            SCAN.pages.filter(keyOverTheMost).map((p) => p.name),
            SCAN.pages.map((p) => [p.name, toHex(tableWire.page.encode(pageStated(p))), readOr(tableWire.page, p.packed)]),
        ]).toEqual([
            13,
            ["after-a-key-one-byte-too-long", "before-a-key-one-byte-too-long"],
            SCAN.pages.map((p) => [p.name, p.packed, keyOverTheMost(p) ? UNREAD : pageStated(p)]),
        ]);
    });

    it("the call reads as its table and its page, and they pack to the very bytes", () => {
        const stated = { table: SCAN.call.table, page: pageStated(SCAN.pages.find((p) => p.name === SCAN.call.page)!) };
        expect([tableWire.scan.decode(fromHex(SCAN.call.body)), toHex(tableWire.scan.encode(stated))]).toEqual([stated, SCAN.call.body]);
    });

    it("each answer packs to the very bytes of its case, and those bytes read as what the case states: the ends of a page of no rows are null, and the ends of the empty key's row are of no bytes", () => {
        expect([
            SCAN.connections.length,
            // (The cases that state an end as null, and the one that states it as no bytes.)
            SCAN.connections.filter((c) => c.startCursor === null && c.endCursor === null).map((c) => c.name),
            SCAN.connections.filter((c) => c.startCursor === "" && c.endCursor === "").map((c) => c.name),
            SCAN.connections.map((c) => [c.name, toHex(tableWire.connection.encode(connectionStated(c))), tableWire.connection.decode(fromHex(c.packed))]),
        ]).toEqual([5, ["no-rows", "no-rows-and-rows-after"], ["the-empty-keys-row"], SCAN.connections.map((c) => [c.name, c.packed, connectionStated(c)])]);
    });
});

const write = (key: number[], value: number[] | null, expect?: number[] | null): Write => ({
    table: "T",
    key: bytes(...key),
    value: value && bytes(...value),
    check: expect !== undefined,
    expect: expect ? bytes(...expect) : null,
});
const first = (n: number, after: Uint8Array | null = null): Page => ({ first: n, after, last: null, before: null });
const last = (n: number, before: Uint8Array | null = null): Page => ({ first: null, after: null, last: n, before });
/** What a call answers; a refusal as its words. */
const said = <T>(answer: Promise<T>): Promise<T | string> => answer.catch((e: Error) => e.message);
const TEXT = new TextEncoder().encode('{"table":"T","key":"01","writes":[],"page":{"first":1}}');
/**
 * A group of two writes of which the first can be read and the second cannot: its `check` is a byte that is neither
 * true nor false. (Where that byte is, is asked of the codec: the one place the two groups differ.)
 */
const unreadableGroup = (): Uint8Array => {
    const group = (check: boolean) => tableWire.apply.encode({ writes: [write([1], [0xaa]), { ...write([2], [0xbb]), check }] });
    const [off, on] = [group(false), group(true)];
    const cannot = Uint8Array.from(off);
    cannot[off.findIndex((byte, at) => byte !== on[at])] = 2;
    return cannot;
};

const GET = "table_get: unreadable arguments";
const SCANNED = "table_scan: unreadable arguments";
const APPLY = "table_apply: unreadable arguments";

/** A store in memory, every call it was given by name, and the three calls of a plugin of `app` on table `T`. */
const noted = () => {
    const calls: string[] = [];
    const inner = createTableStore("alice", memoryBackend());
    const store: TableStore = {
        get: (app, table, key) => (calls.push("get"), inner.get(app, table, key)),
        scan: (app, table, page) => (calls.push("scan"), inner.scan(app, table, page)),
        apply: (app, writes) => (calls.push("apply"), inner.apply(app, writes)),
    };
    const asked = (method: TableMethod, packed: Uint8Array | null | undefined) => tableRequest(store, "app", method, packed, (kept) => kept);
    return {
        calls,
        /** The call with these bytes for its record: its refusal's words. */
        refused: (method: TableMethod, packed: Uint8Array | null | undefined) => said(asked(method, packed).then(() => "answered")),
        kept: (...key: number[]) => inner.get("app", "T", bytes(...key)),
        get: async (...key: number[]) => tableWire.row.decode(await asked("table_get", tableWire.get.encode({ table: "T", key: bytes(...key) }))),
        apply: async (...writes: Write[]) => tableWire.applied.decode(await asked("table_apply", tableWire.apply.encode({ writes }))),
        scan: async (page: Page) => tableWire.connection.decode(await asked("table_scan", tableWire.scan.encode({ table: "T", page }))),
    };
};

describe("a plugin's packed table call, read where the host hands it to the store", () => {
    it("a null value removes the row and a null expect means no row there: neither is a row of no bytes", async () => {
        const t = noted();
        expect([
            // A row of no bytes is written, and is a row: it is read as one, and "no row there" does not hold of it.
            [await t.apply(write([1], [])), await t.kept(1), await t.get(1), await t.apply(write([1], [0xaa], null))],
            // It is removed by a null value, where the row of no bytes is what was expected; then no row is read.
            [await t.apply(write([1], null, [])), await t.kept(1), await t.get(1)],
            // Now "no row there" holds once, and not again.
            [await t.apply(write([1], [0xaa], null)), await t.apply(write([1], [0xbb], null)), await t.get(1)],
        ]).toEqual([[true, bytes(), bytes(), false], [true, null, null], [true, false, bytes(0xaa)]]);
    });

    it("a bound of no bytes is the empty key, a key like any other, and a null bound is no bound; a page of no rows has no ends", async () => {
        const t = noted();
        await t.apply(write([], [0xa0]), write([0], [0xa1]), write([1], [0xa2]), write([0xab], [0xa3]));
        const page = async (asked: Page) => {
            const { edges, pageInfo } = await t.scan(asked);
            return [edges.map((e) => e.node[0]), pageInfo.hasPreviousPage, pageInfo.hasNextPage, pageInfo.startCursor, pageInfo.endCursor];
        };
        const all = [[0xa0, 0xa1, 0xa2, 0xa3], false, false, bytes(), bytes(0xab)];
        expect([await page(first(10, bytes())), await page(first(10)), await page(last(10, bytes())), await page(last(10)), await page(first(1))]).toEqual([
            // After the empty key: the rows after its row, which is a row before the page.
            [[0xa1, 0xa2, 0xa3], true, false, bytes(0), bytes(0xab)],
            all,
            // Before the empty key there is nothing, and its row is a row after the page.
            [[], false, true, null, null],
            all,
            // The empty key's row alone: both ends are its key, of no bytes, and not null.
            [[0xa0], false, true, bytes(), bytes()],
        ]);
    });

    it("the end a page says is its last row's key, and the page asked after it continues there; asked on from the last page's end there are no rows and no end; a page before a key ends before it", async () => {
        const t = noted();
        await t.apply(...[0x0a, 0x0b, 0xa0, 0xaf, 0xfe].map((key) => write([key], [key, 0])));
        const page = async (asked: Page) => {
            const { edges, pageInfo } = await t.scan(asked);
            return { said: [edges.map((e) => [...e.cursor]), pageInfo.hasPreviousPage, pageInfo.hasNextPage], end: pageInfo.endCursor };
        };
        const one = await page(first(2));
        const two = await page(first(2, one.end));
        const three = await page(first(2, two.end));
        const four = await page(first(2, three.end));
        const back = await page(last(2, bytes(0xaf)));
        expect([one.said, two.said, three.said, [four.said, four.end], back.said]).toEqual([
            [[[0x0a], [0x0b]], false, true], [[[0xa0], [0xaf]], true, true], [[[0xfe]], true, false], [[[], true, false], null], [[[0x0b], [0xa0]], true, true],
        ]);
    });

    it("each page of the library's cases, asked through the reader: one with a key over the most is refused as unreadable before the store is called, and a page with no size or with both is refused by the store in the library's words", async () => {
        const t = noted();
        const answered: [string, string][] = [];
        for (const p of SCAN.pages) answered.push([p.name, await t.refused("table_scan", tableWire.scan.encode({ table: "T", page: pageStated(p) }))]);
        expect([answered, t.calls]).toEqual([
            SCAN.pages.map((p) => [p.name, keyOverTheMost(p) ? SCANNED : (p.refused ?? "answered")]),
            // (Every page but the two with a key over the most; the page after a key of exactly the most among them.)
            Array(11).fill("scan"),
        ]);
    });

    it("a group with one write whose key is a byte over the most is refused as unreadable before the store is called; with a key of exactly the most it is applied", async () => {
        const t = noted();
        const key = (length: number) => new Uint8Array(length).fill(0x6b);
        const group = (length: number) => tableWire.apply.encode({ writes: [write([1], [0xaa]), { ...write([], [0xbb]), key: key(length) }] });
        expect([
            [await t.refused("table_apply", group(MAX_KEY + 1)), await t.kept(1), [...t.calls]],
            [await t.refused("table_apply", group(MAX_KEY)), await t.kept(1), await t.kept(...key(MAX_KEY)), await t.kept(...key(MAX_KEY + 1))],
        ]).toEqual([[APPLY, null, []], ["answered", bytes(0xaa), bytes(0xbb), null]]);
    });

    it("what is not the call's record is refused before the store is called, and a whole group for one write of it that cannot be read", async () => {
        const t = noted();
        const whole = tableWire.apply.encode({ writes: [write([1], [0xaa])] });
        expect([
            // No record came with the call (the broker hands none for a call it could not hand on); JSON text; a
            // record cut inside its first bytes.
            await Promise.all([t.refused("table_get", null), t.refused("table_get", undefined), t.refused("table_get", TEXT)]),
            await Promise.all([t.refused("table_scan", null), t.refused("table_scan", TEXT)]),
            await Promise.all([t.refused("table_apply", null), t.refused("table_apply", TEXT), t.refused("table_apply", whole.slice(0, 7))]),
            // The readable write of the group is not applied. And nothing above reached the store.
            [await t.refused("table_apply", unreadableGroup()), await t.kept(1), t.calls],
        ]).toEqual([[GET, GET, GET], [SCANNED, SCANNED], [APPLY, APPLY, APPLY], [APPLY, null, []]]);
    });
});

// THE HOST'S OWN ROWS ARE KEPT UNDER A NAME NO ACCOUNT CAN HAVE (storage-keys.ts `HOST_OWN_APP`), SO NO APP'S TABLE
// CALL NAMES THEM. Over the store as the host has it (IndexedDB, here the tests' fake of it), with the mark written
// and read back by the host's own writer and reader (publish-roots-doors.ts), and each call as its packed record.
describe("the host's own rows and a plugin's table call", () => {
    afterEach(() => vi.unstubAllGlobals());

    it("the name the host's own rows are kept under is no account's text, as the reader of an account's text reads it", () => {
        // (The reader the host itself uses for a text that names an account: a name, a numbered account, the text of
        // a number. 0: the text is none of them.)
        expect(accountNumberFromString(HOST_OWN_APP)).toBe(0n);
    });

    it("the name the host's own rows are kept under is no app's name, as the host reads an app's name; an app's name is one", () => {
        expect([validApp(HOST_OWN_APP), validApp("shop")]).toEqual([false, true]);
    });

    it("a table call stamped with any account's text, on the marks' table at the key of an app's mark, neither reads the host's mark, nor lists it, nor removes it, nor writes over it", async () => {
        const fake = fakeIndexedDb();
        vi.stubGlobal("indexedDB", fake.idb);
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        const unasked = async (): Promise<AppKeySaid> => ({ ok: false, code: "invalid-input", message: "not asked here" });
        const doors = rootsDoors("c0ffee", async () => undefined, unasked, unasked);
        await doors.hold("alice", "shop");
        const store = createTableStore("alice", indexedDbBackend("c0ffee", "alice"));
        const key = markKey("shop");
        /** The table call `method` with the record `packed`, stamped `app` as the broker stamps it: its packed answer. */
        const asked = (app: string, method: TableMethod, packed: Uint8Array) => tableRequest(store, app, method, packed, (kept) => kept);
        /** A group of one write at the key of the host's mark: `value`, or with null the row's removal. */
        const put = (value: Uint8Array | null) => tableWire.apply.encode({ writes: [{ table: MARKS_TABLE, key, value, check: false, expect: null }] });
        // An account's text of each form: the directory's own name, the app the mark is for, the shortest and the
        // longest name, one with digits and hyphens, a numbered account, and the text of a number.
        const stamped = ["key-roots", "shop", "a", "abcdefghijklmnopqrstuvwx", "a1-b2-c3", "key-roots+1", "#paaaaaaaaaaaa"];
        const seen: unknown[] = [];
        for (const app of stamped) {
            seen.push([
                app,
                accountNumberFromString(app) !== 0n,
                tableWire.row.decode(await asked(app, "table_get", tableWire.get.encode({ table: MARKS_TABLE, key }))),
                tableWire.connection.decode(await asked(app, "table_scan", tableWire.scan.encode({ table: MARKS_TABLE, page: first(10) }))).edges,
                tableWire.applied.decode(await asked(app, "table_apply", put(null))),
                tableWire.applied.decode(await asked(app, "table_apply", put(markBytes({ what: "same", kind: 1, at: 1 })))),
            ]);
        }
        // (Each call was answered as a call on a table of the app's own, which held nothing; and the host's mark is
        // there after all of them, as it was written.)
        expect([seen, await doors.held("alice")]).toEqual([stamped.map((app) => [app, true, null, [], true, true]), ["shop"]]);
    });
});

describe("the host's road for a table call (host.ts `tableCall`), with a broker that is a stand-in", () => {
    const turns = () => new Promise((r) => setTimeout(r, 0));
    const none = (more: Partial<Outcome> = {}): Outcome => ({ error: null, request: 0, hostCalls: [], outside: [], log: [], nextDeadline: 0, ...more });
    const hosted = () => {
        const tables = createTableStore("alice", memoryBackend());
        /** Each call the host gave the store, by the app it was for and its name. */
        const stored: string[] = [];
        const given: TableStore = {
            get: (app, table, key) => (stored.push(`${app} get`), tables.get(app, table, key)),
            scan: (app, table, page) => (stored.push(`${app} scan`), tables.scan(app, table, page)),
            apply: (app, writes) => (stored.push(`${app} apply`), tables.apply(app, writes)),
        };
        /** What the broker was answered, by which of its two ways: a table answer read as the answer of the call it is for. */
        const replies: { id: number; said: unknown[] }[] = [];
        const asked = new Map<number, TableMethod>();
        const answer = { table_get: tableWire.row, table_scan: tableWire.connection, table_apply: tableWire.applied };
        const host = new ClientHost({
            user: "alice",
            chain: "c0ffee",
            session: 7,
            now: () => 1000,
            setTimeout: () => undefined,
            clearTimeout: () => undefined,
            log: () => undefined,
            tables: given,
        } as unknown as HostDeps);
        const inner = host as unknown as { broker: unknown; process(outcome: Outcome): void };
        inner.broker = {
            hostReply: (id: number, method: string, json: string) => (replies.push({ id, said: ["host_reply", method, json] }), none()),
            tableReply: (id: number, failed: boolean, body: Uint8Array) =>
                (replies.push({ id, said: ["table_reply", failed ? "failed" : "result", failed ? tableWire.words.decode(body) : answer[asked.get(id)!].decode(body)] }), none()),
            listen: () => undefined,
        };
        let made = 0;
        /**
         * A plugin makes a table call, as the broker hands one out: its one packed record (or none), and no JSON.
         * `app`: the broker's stamp on the call.
         */
        const hand = (method: TableMethod, packed: Uint8Array | null, notification = false, app = "shop") => {
            const id = ++made;
            asked.set(id, method);
            inner.process(none({ hostCalls: [{ id, from: app, app, origin: app, root: 1, own: false, method, json: "", notification, packed }] }));
            return id;
        };
        /** The same, and what the broker is answered for it. */
        const call = async (method: TableMethod, packed: Uint8Array | null, app = "shop") => {
            const id = hand(method, packed, false, app);
            for (let i = 0; i < 20 && !replies.some((r) => r.id === id); ++i) await turns();
            return replies.find((r) => r.id === id)?.said;
        };
        return { tables, stored, replies, hand, call, turns };
    };
    const failed = (words: string) => ["table_reply", "failed", words];

    it("a write, a read and a page are handed over packed and answered packed, by the table call's own way; the store between them holds bytes", async () => {
        const h = hosted();
        const key = bytes(0xff, 0x00, 0x80);
        const row = bytes(0xc3, 0x28);
        const once = tableWire.apply.encode({ writes: [{ table: "T", key, value: row, check: true, expect: null }] });
        expect([
            await h.call("table_apply", once),
            await h.tables.get("shop", "T", key),
            await h.call("table_get", tableWire.get.encode({ table: "T", key })),
            await h.call("table_get", tableWire.get.encode({ table: "T", key: bytes(0xff, 0x00, 0x81) })),
            await h.call("table_scan", tableWire.scan.encode({ table: "T", page: first(10) })),
            // (Its check holds no more: there is a row.)
            await h.call("table_apply", once),
        ]).toEqual([
            ["table_reply", "result", true],
            row,
            ["table_reply", "result", row],
            ["table_reply", "result", null],
            ["table_reply", "result", { edges: [{ node: row, cursor: key }], pageInfo: { hasNextPage: false, hasPreviousPage: false, startCursor: key, endCursor: key }, block: 0 }],
            ["table_reply", "result", false],
        ]);
    });

    it("a call that cannot be read is failed in words by the same way, and nothing is written; the store's own refusal reaches the plugin as it is", async () => {
        const h = hosted();
        const both = SCAN.pages.find((p) => p.name === "both-sizes")!;
        expect([
            // (The broker hands no record for a call it could not hand on.)
            await h.call("table_scan", null),
            await h.call("table_get", TEXT),
            await h.call("table_apply", unreadableGroup()),
            // (The store's own refusal: the library's words for a page with both sizes.)
            await h.call("table_scan", tableWire.scan.encode({ table: "T", page: pageStated(both) })),
            (await h.tables.scan("shop", "T", first(10))).edges,
        ]).toEqual([failed(SCANNED), failed(GET), failed(APPLY), failed(both.refused!), []]);
    });

    it("a table call whose stamp cannot be an app's name is failed in words before the store is called, a read, a page and a write alike, and a row kept under that stamp is as it was; stamped with an app's name the same calls are answered", async () => {
        const h = hosted();
        const key = bytes(1);
        const own = bytes(0x55);
        // (A row of the host's own, at the table and the key the calls name.)
        await h.tables.apply(HOST_OWN_APP, [{ table: "T", key, value: own, check: false, expect: null }]);
        const calls: [TableMethod, Uint8Array][] = [
            ["table_get", tableWire.get.encode({ table: "T", key })],
            ["table_scan", tableWire.scan.encode({ table: "T", page: first(10) })],
            ["table_apply", tableWire.apply.encode({ writes: [write([1], [0xaa])] })],
        ];
        const stamped = async (app: string) => {
            const answered: unknown[] = [];
            for (const [method, packed] of calls) answered.push(await h.call(method, packed, app));
            return answered;
        };
        // The host's own name; no text; a module's address that is no app's name; a node-local service's name.
        const noApp = [HOST_OWN_APP, "", "shop/view", "x-admin"];
        const refused: unknown[] = [];
        for (const app of noApp) refused.push(await stamped(app));
        const reached = [...h.stored];
        expect([refused, reached, await h.tables.get(HOST_OWN_APP, "T", key), await stamped("shop"), h.stored]).toEqual([
            noApp.map(() => calls.map(([method]) => failed(`host: ${method}: only an app has tables, and the call's stamp is no app's name`))),
            [],
            own,
            [
                ["table_reply", "result", null],
                ["table_reply", "result", { edges: [], pageInfo: { hasNextPage: false, hasPreviousPage: false, startCursor: null, endCursor: null }, block: 0 }],
                ["table_reply", "result", true],
            ],
            ["shop get", "shop scan", "shop apply"],
        ]);
    });

    it("a table call that is a notification is answered nothing, and its write is kept", async () => {
        const h = hosted();
        h.hand("table_apply", tableWire.apply.encode({ writes: [write([1], [0xaa])] }), true);
        for (let i = 0; i < 20 && (await h.tables.get("shop", "T", bytes(1))) === null; ++i) await h.turns();
        // (What would follow the write has had its turn.)
        await h.turns();
        expect([await h.tables.get("shop", "T", bytes(1)), h.replies]).toEqual([bytes(0xaa), []]);
    });
});

describe("a broker that takes no packed answer to a table call", () => {
    /** A smallest module that a host could start as its broker (its memory, `alloc`, `start`) and that has no `table_reply`. */
    const withoutTableReply = () => {
        const text = (s: string) => [s.length, ...new TextEncoder().encode(s)];
        const section = (id: number, body: number[]) => [id, body.length, ...body];
        const exported = (name: string, kind: number, index: number) => [...text(name), kind, index];
        const exports = [exported("memory", 2, 0), exported("alloc", 0, 0), exported("start", 0, 1)];
        return Uint8Array.from([
            0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
            // `alloc`: a number to a number (it answers 8). `start`: four numbers to nothing.
            ...section(1, [2, 0x60, 1, 0x7f, 1, 0x7f, 0x60, 4, 0x7f, 0x7f, 0x7f, 0x7f, 0]),
            ...section(3, [2, 0, 1]),
            ...section(5, [1, 0, 1]),
            ...section(7, [exports.length, ...exports.flat()]),
            ...section(10, [2, ...[4, 0, 0x41, 8, 0x0b], ...[2, 0, 0x0b]]),
        ]);
    };

    it("is not started on: the start fails in the words that say why", async () => {
        const module = await WebAssembly.compile(withoutTableReply());
        expect(await Broker.start(module, "alice", "c0ffee", () => undefined).then(() => "started", (e: Error) => e.message)).toBe(BROKER_WITHOUT_TABLES);
    });
});
