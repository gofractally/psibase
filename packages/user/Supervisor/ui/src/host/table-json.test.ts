// @vitest-environment node
// THE HAND-OFF BETWEEN A PLUGIN'S TABLE CALL AND THE TABLE STORE (table-json.ts): the call's JSON holds a key, a
// row and a cursor as hex text, the store holds bytes. First by itself, on a store in memory that notes what it is
// asked; then through the host's own three cases (host.ts), with a broker that is a stand-in.
// (The JSON here is written by this test in the form the broker is read to write: a byte value in upper-case hex,
// an absent optional as null. What the broker really writes: live-wasm.test.ts, where its module is built.)
import { afterEach, describe, expect, it, vi } from "vitest";

import { accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import type { AppKeySaid } from "./app-keys";
import type { HostCall, Outcome } from "./broker";
import { ClientHost, type HostDeps } from "./host";
import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import { MARKS_TABLE, markBytes, markKey } from "./publications";
import { rootsDoors } from "./publish-roots-doors";
import { HOST_OWN_APP } from "./storage-keys";
import { tableApply, tableGet, tableRange } from "./table-json";
import { type TableStore, createTableStore, indexedDbBackend, memoryBackend } from "./tables";

const bytes = (...n: number[]) => new Uint8Array(n);
const write = (key: string, value: string | null, expect?: string | null) => ({ table: "T", key, value, check: expect !== undefined, expect: expect ?? null });
const first = (n: number, after: string | null = null) => ({ first: n, after, last: null, before: null });
const last = (n: number, before: string | null = null) => ({ first: null, after: null, last: n, before });
/** What a call answers; a refusal as its words. */
const said = <T>(answer: Promise<T>): Promise<T | string> => answer.catch((e: Error) => e.message);

/** A store in memory, every call it was given by name, and the three calls of a plugin of `app` on table `T`. */
const noted = () => {
    const calls: string[] = [];
    const inner = createTableStore("alice", memoryBackend());
    const store: TableStore = {
        get: (app, table, key) => (calls.push("get"), inner.get(app, table, key)),
        range: (app, table, page) => (calls.push("range"), inner.range(app, table, page)),
        apply: (app, writes) => (calls.push("apply"), inner.apply(app, writes)),
    };
    return {
        calls,
        store,
        kept: (...key: number[]) => inner.get("app", "T", bytes(...key)),
        get: (key: unknown) => said(tableGet(store, "app", { table: "T", key })),
        apply: (...writes: object[]) => said(tableApply(store, "app", { writes })),
        range: (page: object) => said(tableRange(store, "app", { table: "T", page })),
    };
};

const GET = "table_get: unreadable arguments";
const RANGE = "table_range: unreadable arguments";
const APPLY = "table_apply: unreadable arguments";

describe("a plugin's table call, turned where the host hands it to the store", () => {
    it("hex of either case reaches the store as the same bytes: upper case as the broker writes a byte value, lower case as a plugin writes a cursor", async () => {
        const t = noted();
        expect([
            [await t.apply(write("AB0C", "FF00")), await t.kept(0xab, 0x0c)],
            [await t.get("ab0c"), await t.get("AB0C")],
            [await t.apply(write("aB0c", "01", "Ff00")), await t.kept(0xab, 0x0c)],
        ]).toEqual([[true, bytes(0xff, 0x00)], ["ff00", "ff00"], [true, bytes(1)]]);
    });

    it("what is no hex text, and what is not the call's shape, is refused before the store is called", async () => {
        const t = noted();
        const notHex = ["abc", "zz", "0x01", " 01", [1, 2], 1, undefined];
        // As a key, as a row and as an expected row. (null is no key; as a row or an expected row it is read: below.)
        expect(await Promise.all([
            ...[...notHex, null].flatMap((key) => [t.get(key), t.apply({ ...write("01", "02"), key })]),
            ...notHex.flatMap((value) => [t.apply({ ...write("01", "02"), value }), t.apply({ ...write("01", "02", "03"), expect: value })]),
        ])).toEqual([...[...notHex, null].flatMap(() => [GET, APPLY]), ...notHex.flatMap(() => [APPLY, APPLY])]);
        const notCursors = ["abc", "zz", [1], 7] as unknown as string[];
        expect(await Promise.all(notCursors.flatMap((cursor) => [t.range(first(5, cursor)), t.range(last(5, cursor))]))).toEqual(Array(8).fill("not a cursor"));
        expect(await Promise.all([
            said(tableGet(t.store, "app", { key: "01" })),
            said(tableRange(t.store, "app", { table: "T" })),
            said(tableRange(t.store, "app", { page: first(5) })),
            said(tableApply(t.store, "app", { writes: "01" })),
            t.apply({ ...write("01", "02"), table: 5 }),
            t.apply({ ...write("01", "02"), check: "true" }),
        ])).toEqual([GET, RANGE, RANGE, APPLY, APPLY, APPLY]);
        // A whole group is refused for one write of it that cannot be read: the readable ones are not applied. And
        // nothing above reached the store.
        expect([await t.apply(write("01", "02"), write("0", "02")), t.calls]).toEqual([APPLY, []]);
    });

    it("a cursor that is null, absent or the empty text is no cursor; any other text is a key's bytes", async () => {
        const t = noted();
        await t.apply(write("", "a0"), write("00", "a1"), write("01", "a2"), write("AB", "a3"));
        const nodes = async (page: object) => {
            const answer = await t.range(page);
            return typeof answer === "string" ? answer : answer.edges.map((e) => e.node);
        };
        const all = ["a0", "a1", "a2", "a3"];
        expect([
            await nodes(first(10, "")), await nodes(first(10, null)), await nodes({ first: 10 }), await nodes(last(10, "")),
            await nodes({ last: 2 }), await nodes(first(10, "00")), await nodes(last(10, "01")),
        ]).toEqual([all, all, all, all, ["a2", "a3"], ["a2", "a3"], ["a0", "a1"]]);
    });

    it("the cursor a page ends with continues after it, handed back as it was given or in upper case", async () => {
        const t = noted();
        const keys = ["0a", "0b", "a0", "af", "fe"];
        await t.apply(...keys.map((key) => write(key, key + "00")));
        const page = async (asked: object) => {
            const answer = await t.range(asked);
            return typeof answer === "string" ? { said: answer, end: "" } : { said: [answer.edges.map((e) => e.cursor), answer.pageInfo.hasPreviousPage, answer.pageInfo.hasNextPage], end: answer.pageInfo.endCursor };
        };
        const one = await page(first(2));
        const two = await page(first(2, one.end));
        const three = await page(first(2, two.end.toUpperCase()));
        const back = await page(last(2, "AF"));
        expect([one.said, two.said, three.said, back.said]).toEqual([
            [["0a", "0b"], false, true], [["a0", "af"], true, true], [["fe"], true, false], [["0b", "a0"], true, true],
        ]);
    });

    it("a null value removes the row and a null expect means no row there: neither is a row of no bytes", async () => {
        const t = noted();
        expect([
            // A row of no bytes is written, and is a row: "no row there" does not hold of it.
            [await t.apply(write("01", "")), await t.kept(1), await t.get("01"), await t.apply(write("01", "aa", null))],
            // It is removed by a null value, where the row of no bytes is what was expected.
            [await t.apply(write("01", null, "")), await t.kept(1), await t.get("01")],
            // Now "no row there" holds once, and not again.
            [await t.apply(write("01", "aa", null)), await t.apply(write("01", "bb", null)), await t.get("01")],
        ]).toEqual([[true, bytes(), "", false], [true, null, null], [true, false, "aa"]]);
    });

    it("the answer is lower-case text under a Connection's own member names; a page with no edges has the empty text for both cursors", async () => {
        const t = noted();
        const empty = await t.range(first(5));
        await t.apply(write("ABCD", "FF00EE"), write("ABCE", ""));
        expect([empty, await t.range(first(5))]).toEqual([
            { edges: [], pageInfo: { hasNextPage: false, hasPreviousPage: false, startCursor: "", endCursor: "" }, block: 0 },
            {
                edges: [{ node: "ff00ee", cursor: "abcd" }, { node: "", cursor: "abce" }],
                pageInfo: { hasNextPage: false, hasPreviousPage: false, startCursor: "abcd", endCursor: "abce" },
                block: 0,
            },
        ]);
    });
});

// THE HOST'S OWN ROWS ARE KEPT UNDER A NAME NO ACCOUNT CAN HAVE (storage-keys.ts `HOST_OWN_APP`), SO NO APP'S TABLE
// CALL NAMES THEM. Over the store as the host has it (IndexedDB, here the tests' fake of it), with the mark written
// and read back by the host's own writer and reader (publish-roots-doors.ts).
describe("the host's own rows and a plugin's table call", () => {
    afterEach(() => vi.unstubAllGlobals());
    const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");

    it("the name the host's own rows are kept under is no account's text, as the reader of an account's text reads it", () => {
        // (The reader the host itself uses for a text that names an account: a name, a numbered account, the text of
        // a number. 0: the text is none of them.)
        expect(accountNumberFromString(HOST_OWN_APP)).toBe(0n);
    });

    it("a table call stamped with any account's text, on the marks' table at the key of an app's mark, neither reads the host's mark, nor lists it, nor removes it, nor writes over it", async () => {
        const fake = fakeIndexedDb();
        vi.stubGlobal("indexedDB", fake.idb);
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        const unasked = async (): Promise<AppKeySaid> => ({ ok: false, code: "invalid-input", message: "not asked here" });
        const doors = rootsDoors("c0ffee", async () => undefined, unasked, unasked);
        await doors.hold("alice", "shop");
        const store = createTableStore("alice", indexedDbBackend("c0ffee", "alice"));
        const key = hex(markKey("shop"));
        const over = hex(markBytes({ what: "same", kind: 1, at: 1 }));
        // An account's text of each form: the directory's own name, the app the mark is for, the shortest and the
        // longest name, one with digits and hyphens, a numbered account, and the text of a number.
        const stamped = ["key-roots", "shop", "a", "abcdefghijklmnopqrstuvwx", "a1-b2-c3", "key-roots+1", "#paaaaaaaaaaaa"];
        const seen: unknown[] = [];
        for (const app of stamped) {
            seen.push([
                app,
                accountNumberFromString(app) !== 0n,
                await tableGet(store, app, { table: MARKS_TABLE, key }),
                (await tableRange(store, app, { table: MARKS_TABLE, page: { first: 10 } })).edges,
                await tableApply(store, app, { writes: [{ table: MARKS_TABLE, key, value: null, check: false, expect: null }] }),
                await tableApply(store, app, { writes: [{ table: MARKS_TABLE, key, value: over, check: false, expect: null }] }),
            ]);
        }
        // (Each call was answered as a call on a table of the app's own, which held nothing; and the host's mark is
        // there after all of them, as it was written.)
        expect([seen, await doors.held("alice")]).toEqual([stamped.map((app) => [app, true, null, [], true, true]), ["shop"]]);
    });
});

describe("the host's three table cases (host.ts), with a broker that is a stand-in", () => {
    const turns = () => new Promise((r) => setTimeout(r, 0));
    const none = (more: Partial<Outcome> = {}): Outcome => ({ error: null, request: 0, hostCalls: [], outside: [], log: [], nextDeadline: 0, ...more });
    const made = () => {
        const tables = createTableStore("alice", memoryBackend());
        const replies: { id: number; method: string; json: string }[] = [];
        const host = new ClientHost({
            user: "alice",
            chain: "c0ffee",
            session: 7,
            now: () => 1000,
            setTimeout: () => undefined,
            clearTimeout: () => undefined,
            log: () => undefined,
            tables,
        } as unknown as HostDeps);
        const inner = host as unknown as { broker: unknown; process(outcome: Outcome): void };
        inner.broker = { hostReply: (id: number, method: string, json: string) => (replies.push({ id, method, json }), none()), listen: () => undefined };
        let last = 0;
        /** The plugin of `shop` makes a host call with these arguments; what it is answered. */
        const call = async (method: string, args: unknown) => {
            const id = ++last;
            inner.process(none({ hostCalls: [{ id, from: "shop", app: "shop", origin: "shop", root: 1, method, json: JSON.stringify(args), notification: false } as unknown as HostCall] }));
            for (let i = 0; i < 20 && !replies.some((r) => r.id === id); ++i) await turns();
            const reply = replies.find((r) => r.id === id);
            return reply && [reply.method, JSON.parse(reply.json) as unknown];
        };
        return { tables, call };
    };
    const page = (more: object) => ({ first: null, after: null, last: null, before: null, ...more });

    it("a write, a read and a page arrive as JSON with hex text and are answered as JSON with hex text; the store between them holds bytes", async () => {
        const h = made();
        expect([
            await h.call("table_apply", { writes: [{ table: "T", key: "FF0080", value: "C328", check: true, expect: null }] }),
            await h.tables.get("shop", "T", bytes(0xff, 0x00, 0x80)),
            await h.call("table_get", { table: "T", key: "FF0080" }),
            await h.call("table_get", { table: "T", key: "FF0081" }),
            await h.call("table_range", { table: "T", page: page({ first: 10 }) }),
            await h.call("table_apply", { writes: [{ table: "T", key: "FF0080", value: "00", check: true, expect: null }] }),
        ]).toEqual([
            ["ok", true],
            bytes(0xc3, 0x28),
            ["ok", "c328"],
            ["ok", null],
            ["ok", { edges: [{ node: "c328", cursor: "ff0080" }], pageInfo: { hasNextPage: false, hasPreviousPage: false, startCursor: "ff0080", endCursor: "ff0080" }, block: 0 }],
            ["ok", false],
        ]);
    });

    it("a call that cannot be read is failed in words, and nothing is written", async () => {
        const h = made();
        expect([
            await h.call("table_apply", { writes: [{ table: "T", key: "01", value: "02", check: false, expect: null }, { table: "T", key: "0", value: "02", check: false, expect: null }] }),
            await h.call("table_get", { table: "T", key: "0g" }),
            await h.call("table_range", { table: "T", page: page({ first: 1, after: "0" }) }),
            // (The store's own refusal reaches the plugin as it did.)
            await h.call("table_range", { table: "T", page: page({ first: 1, last: 1 }) }),
            (await h.tables.range("shop", "T", page({ first: 10 }))).edges,
        ]).toEqual([["error", APPLY], ["error", GET], ["error", "not a cursor"], ["error", "a page is `first` or `last`, not both"], []]);
    });
});
