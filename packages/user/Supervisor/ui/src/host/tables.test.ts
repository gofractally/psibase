// The table layer keeps page.rs's and store.rs's rules: these are the cases
// of rust/psibase_client_plugin/src/page.rs's own tests, and the writes'.
import { afterEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import { HOST_TABLES_DB } from "./storage-keys";
import { BytesMap, MAX_PAGE_BYTES, OpenHeldUp, compareBytes, createTableStore, equalBytes, indexedDbBackend, memoryBackend, pageOf, type Connection, type Page, type Write } from "./tables";

const bytes = (...n: number[]) => new Uint8Array(n);
const rows = (n: number): [Uint8Array, Uint8Array][] =>
    Array.from({ length: n }, (_, i) => [bytes(i), bytes(i + 100)]);
const first = (n: number, after: Uint8Array | null = null) => ({ first: n, after, last: null, before: null });
const last = (n: number, before: Uint8Array | null = null) => ({ first: null, after: null, last: n, before });
const nodes = (c: Connection) => c.edges.map((e) => e.node);
const keys = [bytes(), bytes(0), bytes(0, 0), bytes(0, 255), bytes(2), bytes(10), bytes(128), bytes(255), bytes(255, 255)];
const write = (table: string, key: Uint8Array, value: Uint8Array | null, expect?: Uint8Array | null): Write => ({
    table, key, value, check: expect !== undefined, expect: expect ?? null,
});

describe("byte keys", () => {
    it("compares unsigned bytes by content and sorts a prefix before its extensions", () => {
        expect(keys.slice().reverse().sort(compareBytes)).toEqual(keys);
        expect(equalBytes(bytes(1, 2, 3).subarray(1), bytes(2, 3))).toBe(true);
        expect(equalBytes(null, null)).toBe(true);
        expect(equalBytes(null, bytes())).toBe(false);
        expect(equalBytes(bytes(1), bytes(1, 0))).toBe(false);
    });

    it("owns only the key view and never exposes its mutable index", () => {
        const source = bytes(4, 2, 7);
        const map = new BytesMap([[source.subarray(1, 2), "first"]]);
        source.fill(9);
        expect(map.has(bytes(2))).toBe(true);
        expect(map.set(bytes(2), "second").set(bytes(10), "third").size).toBe(2);
        for (const k of map.keys()) k.fill(0);
        for (const [k] of map) k.fill(1);
        expect(map.get(bytes(2))).toBe("second");
        expect([...map.values()]).toEqual(["second", "third"]);
        expect(map.delete(bytes(2))).toBe(true);
        expect(map.delete(bytes(2))).toBe(false);
        map.clear();
        expect(map.size).toBe(0);
    });
});

describe("pageOf", () => {
    it("forward pages cover the list once", () => {
        const m = rows(7);
        const a = pageOf(m, first(3));
        expect(nodes(a)).toEqual([bytes(100), bytes(101), bytes(102)]);
        expect([a.pageInfo.hasNextPage, a.pageInfo.hasPreviousPage]).toEqual([true, false]);
        const b = pageOf(m, first(3, a.pageInfo.endCursor));
        expect(nodes(b)).toEqual([bytes(103), bytes(104), bytes(105)]);
        expect([b.pageInfo.hasNextPage, b.pageInfo.hasPreviousPage]).toEqual([true, true]);
        const c = pageOf(m, first(3, b.pageInfo.endCursor));
        expect(nodes(c)).toEqual([bytes(106)]);
        expect([c.pageInfo.hasNextPage, c.pageInfo.hasPreviousPage]).toEqual([false, true]);
    });
    it("backward pages come in the list's order, from its end", () => {
        const m = rows(7);
        const a = pageOf(m, last(3));
        expect(nodes(a)).toEqual([bytes(104), bytes(105), bytes(106)]);
        expect([a.pageInfo.hasNextPage, a.pageInfo.hasPreviousPage]).toEqual([false, true]);
        const b = pageOf(m, last(3, a.pageInfo.startCursor));
        expect(nodes(b)).toEqual([bytes(101), bytes(102), bytes(103)]);
        expect([b.pageInfo.hasNextPage, b.pageInfo.hasPreviousPage]).toEqual([true, true]);
    });
    it("an empty table and a crossed window are a page of no rows, and such a page has no ends: both are null", () => {
        const none = { hasNextPage: false, hasPreviousPage: false, startCursor: null, endCursor: null };
        // (The crossed window lies inside the table: rows are on both sides of it, and it says of neither.)
        const crossed = pageOf(rows(5), { first: 5, after: bytes(3), last: null, before: bytes(2) });
        expect([pageOf([], first(5)).pageInfo, crossed.edges, crossed.pageInfo]).toEqual([none, [], none]);
    });
    it("the ends of a page that holds the empty key's row are that key, of no bytes, and not null", () => {
        const table: [Uint8Array, Uint8Array][] = [[bytes(), bytes(7)], [bytes(1), bytes(8)]];
        const { startCursor, endCursor } = pageOf(table, first(1)).pageInfo;
        expect([startCursor, endCursor]).toEqual([bytes(), bytes()]);
    });
    it("never gives more than 100 rows, whatever is asked", () => {
        expect(pageOf(rows(150), first(1000)).edges.length).toBe(100);
        expect(pageOf(rows(150), first(1000)).pageInfo.hasNextPage).toBe(true);
    });
    it("refuses what is not a cursor; a page with no size and one with both, each in the library's words", () => {
        const refused = (page: Page) => {
            try {
                pageOf(rows(3), page);
                return "answered";
            } catch (e) {
                return (e as Error).message;
            }
        };
        expect([
            refused(first(1, "00" as unknown as Uint8Array)),
            refused({ first: null, after: null, last: null, before: null }),
            refused({ first: 1, after: null, last: 1, before: null }),
        ]).toEqual(["not a cursor", "a page needs a size: `first` or `last`", "a page is `first` (+ `after`) or `last` (+ `before`), not both"]);
    });
});

// THE MOST BYTES OF ONE PAGE (tables.ts `MAX_PAGE_BYTES`). A table is stated by its keys and THE LENGTHS OF ITS
// VALUES, and a case by the page asked of it: the keys of the rows the page holds, and what it says of rows beyond
// it. The lengths are stated by the most itself (its half, itself, one byte more), so the same cases are walked with
// a small most over the rows' list and with the store's own figure through each store.
type Cut = { name: string; table: [key: number, length: number][]; page: Page; rows: number[]; next: boolean; previous: boolean };
const cuts = (most: number): Cut[] => {
    const half = most / 2;
    return [
        { name: "rows that are together exactly the most are one page", table: [[1, half], [2, half], [3, 1]], page: first(10), rows: [1, 2], next: true, previous: false },
        { name: "a row that would pass the most by one byte is left to the next page", table: [[1, half], [2, half + 1], [3, 1]], page: first(10), rows: [1], next: true, previous: false },
        { name: "a first row that is over the most by itself is given, alone", table: [[1, most + 1], [2, 1]], page: first(10), rows: [1], next: true, previous: false },
        { name: "rows of no bytes do not end a page that is at the most", table: [[1, most], [2, 0], [3, 0], [4, 1]], page: first(10), rows: [1, 2, 3], next: true, previous: false },
        { name: "a page after a key is counted from its own first row", table: [[1, most], [2, half], [3, half], [4, 1]], page: first(10, bytes(1)), rows: [2, 3], next: true, previous: true },
        { name: "a page asked from the end ends before the row that would pass, and says a previous page", table: [[1, 1], [2, half + 1], [3, half]], page: last(10), rows: [3], next: false, previous: true },
        { name: "a page asked from the end holds the rows that are together exactly the most", table: [[1, 1], [2, half], [3, half]], page: last(10), rows: [2, 3], next: false, previous: true },
        { name: "a page asked from the end gives a last row that is over the most by itself, alone", table: [[1, 1], [2, most + 1]], page: last(10), rows: [2], next: false, previous: true },
        { name: "a table within the most is one page that says of no other", table: [[1, half], [2, half]], page: first(10), rows: [1, 2], next: false, previous: false },
    ];
};
/** The table of a case: each value of its length, filled with its key. */
const cutTable = (c: Cut): [Uint8Array, Uint8Array][] => c.table.map(([key, length]) => [bytes(key), new Uint8Array(length).fill(key)]);
/** What a page says, as a case states it; and that each row it holds has its own length and its own first and last byte. */
const cutSaid = (c: Cut, page: Connection) => ({
    rows: page.edges.map((e) => e.cursor[0]),
    whole: page.edges.every(({ node, cursor: [key] }) => {
        const length = c.table.find(([k]) => k === key)![1];
        return node.length === length && (length === 0 || (node[0] === key && node[length - 1] === key));
    }),
    next: page.pageInfo.hasNextPage,
    previous: page.pageInfo.hasPreviousPage,
    ends: [page.pageInfo.startCursor, page.pageInfo.endCursor],
});
const cutStated = (c: Cut) => ({ rows: c.rows, whole: true, next: c.next, previous: c.previous, ends: [bytes(c.rows[0]), bytes(c.rows[c.rows.length - 1])] });

describe("the most bytes of one page", () => {
    it("the figure is 32 MiB", () => {
        expect(MAX_PAGE_BYTES).toBe(33554432);
    });

    it("over a list of rows, with a small most: each case's page holds the rows stated and says what is stated of rows beyond", () => {
        const all = cuts(8);
        expect(all.map((c) => [c.name, cutSaid(c, pageOf(cutTable(c), c.page, 8))])).toEqual(all.map((c) => [c.name, cutStated(c)]));
    });

    it("pages asked one after the other, each from the last one's end, hold every row once, in either direction", () => {
        // (Values of 3 bytes and a most of 8: two rows a page, though ten are asked for.)
        const table: [Uint8Array, Uint8Array][] = Array.from({ length: 7 }, (_, i) => [bytes(i), bytes(i, i, i)]);
        const walked = (forward: boolean) => {
            const pages: number[][] = [];
            let end: Uint8Array | null = null;
            for (;;) {
                const page = pageOf(table, forward ? first(10, end) : last(10, end), 8);
                pages.push(page.edges.map((e) => e.cursor[0]));
                if (!(forward ? page.pageInfo.hasNextPage : page.pageInfo.hasPreviousPage)) return pages;
                end = forward ? page.pageInfo.endCursor : page.pageInfo.startCursor;
            }
        };
        expect([walked(true), walked(false)]).toEqual([[[0, 1], [2, 3], [4, 5], [6]], [[5, 6], [3, 4], [1, 2], [0]]]);
    });

    /** A store whose tables only list their rows: the store itself cuts their pages. */
    const listed = () => {
        const inner = memoryBackend();
        return createTableStore("alice", (app, table) => {
            const { rows, get, put } = inner(app, table);
            return { rows, get, put };
        });
    };
    it.each([
        ["the store in memory", () => createTableStore("alice", memoryBackend())],
        ["a store whose tables only list their rows", listed],
    ])("through %s, with the store's own most: each case's page holds the rows stated and says what is stated of rows beyond", async (_, made) => {
        const all = cuts(MAX_PAGE_BYTES);
        const said: unknown[] = [];
        for (const c of all) {
            const store = made();
            await store.apply("app", cutTable(c).map(([key, value]) => write("T", key, value)));
            said.push([c.name, cutSaid(c, await store.scan("app", "T", c.page))]);
        }
        expect(said).toEqual(all.map((c) => [c.name, cutStated(c)]));
    }, 120_000);
});

describe("a table store", () => {
    it("applies a group of writes whole, or not at all", async () => {
        const store = createTableStore("alice", memoryBackend());
        expect(await store.apply("app", [write("T", bytes(1), bytes(10)), write("U", bytes(2), bytes(11))])).toBe(true);
        expect(await store.apply("app", [write("T", bytes(1), bytes(12)), write("U", bytes(2), bytes(13), bytes(1))])).toBe(false);
        expect(await store.get("app", "T", bytes(1))).toEqual(bytes(10));
        expect(await store.apply("app", [write("T", bytes(9), bytes(), null), write("U", bytes(2), null, bytes(11))])).toBe(true);
        expect(await store.get("app", "U", bytes(2))).toBe(null);
        expect(nodes(await store.scan("app", "T", first(10)))).toEqual([bytes(10), bytes()]);
        expect(await store.apply("app", [write("T", bytes(9), bytes(3), null)])).toBe(false);
        expect(await store.apply("app", [write("T", bytes(9), bytes(4), bytes()), write("T", bytes(9), null, bytes())])).toBe(true);
        expect(await store.get("app", "T", bytes(9))).toBeNull();
    });
    it("preserves empty keys and pages sliced binary cursors in both directions", async () => {
        const store = createTableStore("alice", memoryBackend());
        await store.apply("app", keys.map((k) => write("T", k, k)).reverse());
        expect(nodes(await store.scan("app", "T", first(10)))).toEqual(keys);
        expect(nodes(await store.scan("app", "T", first(3, bytes())))).toEqual(keys.slice(1, 4));
        const end = bytes(10, 255, 255, 4).subarray(1, 3);
        expect(nodes(await store.scan("app", "T", last(2, end)))).toEqual(keys.slice(-3, -1));
        const none = await store.scan("app", "T", last(2, bytes()));
        expect(none.edges).toHaveLength(0);
        expect(none.pageInfo.hasNextPage).toBe(true);
    });
    it("snapshots writes before the lock and returns isolated keys and values", async () => {
        const backend = memoryBackend();
        // (The lock is the test's own, and is given only after the caller has written over its buffer.)
        let give = () => {};
        const held = new Promise<void>((resolve) => (give = resolve));
        const store = createTableStore("alice", backend, async (_, run) => (await held, run()));
        const input = bytes(9, 2, 3, 4, 9);
        const saved = store.apply("app", [write("T", input.subarray(1, 2), input.subarray(2, 4))]);
        input.fill(0);
        give();
        expect(await saved).toBe(true);
        (await store.get("app", "T", bytes(2)))?.fill(1);
        const page = await store.scan("app", "T", first(1));
        page.edges[0].node.fill(2);
        page.pageInfo.startCursor!.fill(3);
        const [[key, value]] = await backend("app", "T").rows();
        key.fill(4);
        value.fill(5);
        expect(await store.get("app", "T", bytes(2))).toEqual(bytes(3, 4));
    });
    it("rejects a batch across independent adapters before either one is written", async () => {
        const store = createTableStore("alice", memoryBackend());
        const other = memoryBackend()("app", "Bound");
        store.bind("app", "Bound", other);
        await expect(store.apply("app", [write("T", bytes(1), bytes(1)), write("Bound", bytes(2), bytes(2))])).rejects.toThrow(/atomic/);
        expect(await store.get("app", "T", bytes(1))).toBeNull();
        expect(await other.get(bytes(2))).toBeNull();
    });
    it("keeps one app's tables from another's, and a bound table where its adapter says", async () => {
        const store = createTableStore("alice", memoryBackend());
        await store.apply("one", [write("T", bytes(1), bytes(1))]);
        expect(await store.get("two", "T", bytes(1))).toBe(null);
        const elsewhere = new BytesMap<Uint8Array>([[bytes(2), bytes(5)]]);
        store.bind("one", "Bound", {
            rows: async () => [...elsewhere].reverse(),
            get: async (k) => elsewhere.get(k) ?? null,
            put: async (changes) => {
                for (const [k, v] of changes) {
                    if (v === null) elsewhere.delete(k);
                    else elsewhere.set(k, v);
                }
            },
        });
        expect(await store.get("one", "Bound", bytes(2))).toEqual(bytes(5));
        expect(await store.apply("one", [write("Bound", bytes(2), bytes(6), bytes(5)), write("Bound", bytes(10), bytes(), null)])).toBe(true);
        expect([...elsewhere.keys()]).toEqual([bytes(2), bytes(10)]);
        const cursor = bytes(2);
        const result = store.scan("one", "Bound", first(5, cursor));
        cursor.fill(10);
        expect(nodes(await result)).toEqual([bytes()]);
        (await store.get("one", "Bound", bytes(2)))!.fill(9);
        expect(nodes(await store.scan("one", "Bound", first(5)))).toEqual([bytes(6), bytes()]);
    });
});

describe("IndexedDB binary tables", () => {
    afterEach(() => vi.unstubAllGlobals());
    const device = () => {
        const fake = fakeIndexedDb();
        vi.stubGlobal("indexedDB", fake.idb);
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        const backend = indexedDbBackend("chain", "alice", fake.idb);
        return { backend, fake, store: createTableStore("alice", backend) };
    };
    /**
     * The keys the store's rows have, each binary part as THE BYTES IT HOLDS: `toEqual` finds any two ArrayBuffers
     * equal, whatever their bytes and their length, and compares a Uint8Array byte for byte.
     */
    const stored = (fake: ReturnType<typeof fakeIndexedDb>) =>
        fake.keys(HOST_TABLES_DB, "rows")?.map((key) => (key as unknown[]).map((part) => (part instanceof ArrayBuffer ? new Uint8Array(part) : part)));

    /** A device whose table `T` of `app` holds `data`, and every transaction its database is asked for after that. */
    const observeReads = async (data = rows(3)) => {
        const context = device();
        const open = vi.spyOn(context.fake.idb, "open");
        await context.backend("app", "T").put(data);
        const db = (open.mock.results[0].value as IDBOpenDBRequest).result;
        open.mockRestore();
        const transact = db.transaction.bind(db);
        return { ...context, transact, transactions: vi.spyOn(db, "transaction") };
    };

    const countReads = async (data: [Uint8Array, Uint8Array][]) => {
        const { store, transact, transactions } = await observeReads(data);
        const counts: { method: string; calls(): number }[] = [];
        transactions.mockImplementation((...args) => {
            const tx = transact(...args);
            const table = tx.objectStore("rows");
            vi.spyOn(tx, "objectStore").mockReturnValue(table);
            for (const method of ["get", "getKey", "getAll", "getAllKeys", "openCursor", "openKeyCursor"] as const) {
                const spy = vi.spyOn(table, method);
                counts.push({ method, calls: () => spy.mock.calls.length });
            }
            return tx;
        });
        const count = (method?: string) =>
            counts.reduce((n, entry) => n + (!method || entry.method === method ? entry.calls() : 0), 0);
        return { store, count };
    };

    const valuesRead = async <T>(run: () => Promise<T>) => {
        const clone = vi.spyOn(globalThis, "structuredClone");
        try {
            const result = await run();
            const values = clone.mock.calls.flatMap(([v]) => v instanceof Uint8Array ? [v[0]] : []);
            return { result, values: new Set(values) };
        } finally {
            clone.mockRestore();
        }
    };

    it("shares a forward boundary probe without sharing flags or buffers across overlapping pages", async () => {
        const data = rows(8);
        const { store, count } = await countReads(data);
        const pages = [
            first(2, bytes(2)), first(2, bytes()), first(2, bytes(2)), first(0, bytes(5)),
            { ...first(3, bytes(1)), before: bytes(3) }, first(1, bytes(9)), first(2, bytes(5)),
        ];
        const results = await Promise.all(pages.map((p) => store.scan("app", "T", p)));
        expect(results).toEqual(pages.map((p) => pageOf(data, p)));
        expect(count("getKey")).toBeLessThanOrEqual(1);
        results[0].edges[0].node.fill(0);
        results[0].edges[0].cursor.fill(0);
        expect(results[2]).toEqual(pageOf(data, pages[2]));
    });

    it("compares each reverse cursor to the last key of its own table", async () => {
        const data = rows(6);
        const { store, count } = await countReads(data);
        const pages = [last(3, bytes(5)), last(1, bytes(9)), last(0, bytes(1)), last(2, bytes())];
        const results = await Promise.all([
            ...pages.map((p) => store.scan("app", "T", p)),
            store.scan("app", "empty", pages[0]),
        ]);
        expect(results).toEqual([...pages.map((p) => pageOf(data, p)), pageOf([], pages[0])]);
        expect(count("openKeyCursor")).toBe(2);
    });

    it("separates page lookahead from nearby point reads and retains original cursor bytes", async () => {
        const data = rows(24);
        const { store, count } = await countReads(data);
        const window = { ...first(2, bytes(2)), before: bytes(6) };
        const other = { ...first(1, bytes(7)), before: bytes(10) };
        const pending = Promise.all([
            store.get("app", "T", bytes(11)),
            store.scan("app", "T", window),
            store.get("app", "T", bytes(1)),
            store.scan("app", "T", other),
        ]);
        const expected = [bytes(111), pageOf(data, window), bytes(101), pageOf(data, other)];
        window.after!.fill(255);
        other.before.fill(0);
        expect(await pending).toEqual(expected);
        expect(count("getAllKeys")).toBe(1);
    });

    it("keeps the point at an exclusive page boundary", async () => {
        const data = rows(12);
        const { store } = await observeReads(data);
        const page = { ...first(3, bytes(6)), before: bytes(10) };
        expect(await Promise.all([
            store.get("app", "T", bytes(10)),
            store.get("app", "T", bytes(0)),
            store.scan("app", "T", page),
            store.get("app", "T", bytes(3)),
        ])).toEqual([bytes(110), bytes(100), pageOf(data, page), bytes(103)]);
    });

    it("reads shuffled contiguous keys in fewer requests and preserves an empty key", async () => {
        const data: [Uint8Array, Uint8Array][] = keys.map((k, i) => [k, bytes(i)]);
        const { store, count } = await countReads(data);
        const order = [5, 1, 0, 7, 8, 4, 3, 2, 6];
        expect(await Promise.all(order.map((i) => store.get("app", "T", keys[i])))).toEqual(order.map((i) => bytes(i)));
        expect(count()).toBeLessThan(order.length);
    });

    it("keeps sparse, missing and repeated lookups off unrelated row values", async () => {
        const { store, count } = await countReads(rows(50));
        const order = [41, 2, 9, 0, 35, 18, 23, 47, 55];
        const { result, values } = await valuesRead(() => Promise.all(order.map((i) => store.get("app", "T", bytes(i)))));
        expect(result).toEqual(order.map((i) => i >= 50 ? null : bytes(i + 100)));
        expect(values).toEqual(new Set(order.filter((i) => i < 50).map((i) => i + 100)));
        expect(count("getAllKeys")).toBe(1);
        expect(count("get")).toBe(order.length);
        const repeated = await Promise.all([1, 2, 3, 3, 4, 5, 6].map((i) => store.get("app", "T", bytes(i))));
        repeated[2]!.fill(0);
        expect(repeated[3]).toEqual(bytes(103));
    });

    it.each([false, true])("batches bounded pages without fetching values from gaps (gaps present: %s)", async (gaps) => {
        const data: [Uint8Array, Uint8Array][] = [];
        const pages = Array.from({ length: 8 }, (_, i) => {
            data.push([bytes(i, 1), bytes(i * 2)], [bytes(i, 2), bytes(i * 2 + 1)]);
            if (gaps) data.push([bytes(i, 3), bytes(255)]);
            return { ...first(2, bytes(i)), before: bytes(i, 3) };
        });
        const { store, count } = await countReads(data);
        const { result, values } = await valuesRead(() => Promise.all(pages.map((p) => store.scan("app", "T", p))));
        expect(result).toEqual(pages.map((p) => pageOf(data, p)));
        expect(count("getKey")).toBeLessThanOrEqual(1);
        if (!gaps) expect(count()).toBeLessThan(pages.length);
        expect(values).toEqual(new Set(Array.from({ length: 16 }, (_, i) => i)));
    });

    it("shares a transaction across point reads and independent forward and reverse cursors", async () => {
        const { store, transactions } = await observeReads();
        const key = bytes(1);
        const reads = Promise.all([
            store.get("app", "T", key),
            store.scan("app", "T", first(1, key)),
            store.scan("app", "T", last(1, key)),
            store.get("app", "U", key),
        ]);
        key.fill(0);
        expect(await reads).toEqual([
            bytes(101), pageOf(rows(3), first(1, bytes(1))), pageOf(rows(3), last(1, bytes(1))), null,
        ]);
        expect(transactions).toHaveBeenCalledTimes(1);
    });

    it("starts another transaction after 64 reads and keeps each app, account and chain separate", async () => {
        const { backend, fake, transactions } = await observeReads();
        const carol = indexedDbBackend("chain", "carol", fake.idb);
        const elsewhere = indexedDbBackend("other", "alice", fake.idb);
        const t = backend("app", "T");
        const reads = await Promise.all([
            ...Array.from({ length: 65 }, (_, i) => t.get(bytes(i % 3))),
            backend("other", "T").get(bytes(0)),
            carol("app", "T").get(bytes(0)),
            elsewhere("app", "T").get(bytes(0)),
        ]);
        expect(reads.slice(0, 65)).toEqual(Array.from({ length: 65 }, (_, i) => bytes(100 + i % 3)));
        expect(reads.slice(65)).toEqual([null, null, null]);
        expect(transactions).toHaveBeenCalledTimes(3);
    });

    it("keeps reads on opposite sides of a write in separate snapshots", async () => {
        const { backend, transactions } = await observeReads();
        const t = backend("app", "T");
        expect(await Promise.all([
            t.get(bytes(0)), t.put([[bytes(0), bytes(9)]]), t.get(bytes(0)),
        ])).toEqual([bytes(100), undefined, bytes(9)]);
        expect(transactions.mock.calls.map(([, mode]) => mode ?? "readonly"))
            .toEqual(["readonly", "readwrite", "readonly"]);
    });

    it("rejects every read on a late abort and opens a fresh transaction for the next read", async () => {
        const { store, transact, transactions } = await observeReads();
        transactions.mockImplementationOnce((...args) => {
            const tx = transact(...args);
            queueMicrotask(() => { tx.oncomplete = tx.onabort; });
            return tx;
        });
        const outcomes = await Promise.allSettled([
            store.get("app", "T", bytes(1)),
            store.scan("app", "T", first(1)),
        ]);
        expect(outcomes.map((o) => o.status)).toEqual(["rejected", "rejected"]);
        expect(await store.get("app", "T", bytes(1))).toEqual(bytes(101));
        expect(transactions).toHaveBeenCalledTimes(2);
    });

    it("uses binary primary keys and stores only the row's own bytes", async () => {
        const { backend, fake } = device();
        const row = bytes(7, 8, 9, 10);
        const t = backend("app", "T");
        const pending = t.put([[row.subarray(1, 2), row.subarray(2, 3)]]);
        row.fill(0);
        await pending;
        expect(stored(fake)).toEqual([["chain", "alice", "app", "T", bytes(8)]]);
        const result = await t.get(bytes(8));
        expect(result).toEqual(bytes(9));
        expect(result!.buffer.byteLength).toBe(1);
        result!.fill(4);
        expect([await t.get(bytes(8)), await backend("app", "U").get(bytes(8))]).toEqual([bytes(9), null]);
        const expected = bytes(9);
        const update = backend.applyBatch("app", [write("T", bytes(8), bytes(), expected)]);
        expected.fill(1);
        expect(await update).toBe(true);
        expect(await t.get(bytes(8))).toEqual(bytes());
    });

    it("matches the byte order and page flags of the in-memory store, including the empty key", async () => {
        const { backend, store } = device();
        const sorted: [Uint8Array, Uint8Array][] = keys.map((k) => [k, k]);
        await store.apply("app", keys.map((k) => write("T", k, k)).reverse());
        expect(await backend("app", "T").rows()).toEqual(sorted);
        for (const k of [...keys, bytes(0, 4), bytes(1, 255, 3).subarray(1, 2)]) {
            for (const p of [first(2, k), last(2, k), first(0, k), last(0, k), { ...first(3, k), before: bytes(10) }]) {
                expect(await store.scan("app", "T", p)).toEqual(pageOf(sorted, p));
            }
        }
    });

    it("gives at most 100 rows of a longer table from either end, and says that there are more", async () => {
        const { backend, store } = device();
        await backend("app", "T").put(rows(103));
        expect([await store.scan("app", "T", first(1000)), await store.scan("app", "T", last(1000))]).toEqual([
            pageOf(rows(103), first(100)), pageOf(rows(103), last(100)),
        ]);
    });

    it("the most bytes of one page, with the store's own most: each case's page holds the rows stated and says what is stated of rows beyond", async () => {
        const all = cuts(MAX_PAGE_BYTES);
        const said: unknown[] = [];
        for (const c of all) {
            const { store } = device();
            await store.apply("app", cutTable(c).map(([key, value]) => write("T", key, value)));
            said.push([c.name, cutSaid(c, await store.scan("app", "T", c.page))]);
        }
        expect(said).toEqual(all.map((c) => [c.name, cutStated(c)]));
    }, 120_000);

    it("a page between two keys ends by its bytes as a page with one bound does", async () => {
        // (A page with both bounds is read by another road of this store than one with a single bound.)
        const half = MAX_PAGE_BYTES / 2;
        const table: [Uint8Array, Uint8Array][] = [[bytes(1), bytes(1)], [bytes(2), new Uint8Array(half)], [bytes(3), new Uint8Array(half + 1)], [bytes(4), bytes(4)], [bytes(5), bytes(5)]];
        const { store } = device();
        await store.apply("app", table.map(([key, value]) => write("T", key, value)));
        const page = await store.scan("app", "T", { ...first(10, bytes(1)), before: bytes(5) });
        expect([page.edges.map((e) => [e.cursor[0], e.node.length]), page.pageInfo.hasNextPage, page.pageInfo.hasPreviousPage]).toEqual([[[2, half]], true, true]);
    }, 120_000);

    it("checks each expected value against the original snapshot, even with duplicate keys", async () => {
        const { store } = device();
        await store.apply("app", [write("T", bytes(), bytes()), write("U", bytes(1), bytes(9))]);
        expect(await store.apply("app", [
            write("U", bytes(1), null, bytes(9)), write("T", bytes(), bytes(2), bytes()), write("T", bytes(), null, null),
        ])).toBe(false);
        expect(await store.get("app", "U", bytes(1))).toEqual(bytes(9));
        expect(await store.get("app", "T", bytes())).toEqual(bytes());
        expect(await store.apply("app", [
            write("U", bytes(1), null, bytes(9)), write("T", bytes(), bytes(2), bytes()), write("T", bytes(), null, bytes()),
        ])).toBe(true);
        expect(await store.get("app", "U", bytes(1))).toBeNull();
        expect(await store.get("app", "T", bytes())).toBeNull();
    });

    it("reads a batch's checks and makes its writes in ONE transaction, over two tables too", async () => {
        const { store, transactions } = await observeReads();
        const applied = await store.apply("app", [write("T", bytes(0), bytes(9), bytes(100)), write("U", bytes(1), bytes(1), null)]);
        expect([applied, transactions.mock.calls.map(([, mode]) => mode)]).toEqual([true, ["readwrite"]]);
    });

    // THE STEP TO VERSION 2 (storage-keys.ts `upgradeHostTables`), on the tests' fake of IndexedDB: a database as
    // version 1 wrote it (hex text for a key and for a row; one row of a plugin's, one of the host's own marks) is
    // opened by the store. (The same in a browser's own IndexedDB: e2e/tables.test.mts.)
    it("brings a version-1 database to version 2 with its store emptied, and keeps what is written after", async () => {
        const { backend, fake } = device();
        const old = [["chain", "alice", "app", "T", "01"], ["chain", "alice", "key-roots", "published", "726f773a617070"]];
        await new Promise<void>((resolve, reject) => {
            const open = fake.idb.open(HOST_TABLES_DB, 1);
            open.onupgradeneeded = () => open.result.createObjectStore("rows");
            open.onerror = () => reject(open.error);
            open.onsuccess = () => {
                const tx = open.result.transaction("rows", "readwrite");
                tx.objectStore("rows").put("aa", old[0]);
                tx.objectStore("rows").put("72656d6f7665643a31", old[1]);
                tx.oncomplete = () => resolve();
            };
        });
        expect([fake.version(HOST_TABLES_DB), fake.keys(HOST_TABLES_DB, "rows")]).toEqual([1, old]);
        const t = backend("app", "T");
        const opened = [await t.get(bytes(1)), fake.version(HOST_TABLES_DB), fake.keys(HOST_TABLES_DB, "rows")];
        await t.put([[bytes(1), bytes(2)]]);
        expect([opened, await t.get(bytes(1)), stored(fake)]).toEqual([
            [null, 2, []], bytes(2), [["chain", "alice", "app", "T", bytes(1)]],
        ]);
    });

    // THE SAME STEP WHERE THE STORE LACKS: a version-1 database with no store at all, which is what an open by the
    // name alone makes of a database that was not there. The step makes the store, and the database opens.
    it("makes the store in a version-1 database that has none, and the database opens", async () => {
        const { backend, fake } = device();
        await new Promise<void>((resolve, reject) => {
            const open = fake.idb.open(HOST_TABLES_DB);
            open.onerror = () => reject(open.error);
            open.onsuccess = () => (open.result.close(), resolve());
        });
        const before = [fake.version(HOST_TABLES_DB), fake.keys(HOST_TABLES_DB, "rows")];
        const t = backend("app", "T");
        const kept = await t.put([[bytes(1), bytes(2)]]).then(() => t.get(bytes(1))).catch(() => "not opened");
        expect([before, kept, fake.version(HOST_TABLES_DB), stored(fake)]).toEqual([
            [1, undefined], bytes(2), 2, [["chain", "alice", "app", "T", bytes(1)]],
        ]);
    });

    // AN OPEN THAT IS HELD UP: the database is at an older version, and another connection to it has not closed yet. A
    // browser says `blocked` to such an open and goes on waiting; it ends the open only when that connection closes.
    // THE WORDS SAY WHAT IS KNOWN THEN (still open elsewhere in this browser: where is not known, nor whether it will
    // close) AND WHAT A PERSON CAN DO, the steps in their order. They name the thing as a person knows it.
    // On the tests' fake of IndexedDB (idb-fake.ts `holdUp`, `connections`).
    it("an open that is held up fails in words that say what is known and what to do, at once, for its call and for one that comes while it is held up, with no second open; the connection that arrives later is closed, and the next call opens the database anew", async () => {
        const { backend, fake } = device();
        /** Turns of the microtask queue, which is all the fake answers on: no clock. */
        const turns = async () => {
            for (let i = 0; i < 100; ++i) await Promise.resolve();
        };
        // A database as version 1 had it, and a connection to it that stays open.
        const old = await new Promise<IDBDatabase>((resolve, reject) => {
            const open = fake.idb.open(HOST_TABLES_DB, 1);
            open.onupgradeneeded = () => open.result.createObjectStore("rows");
            open.onerror = () => reject(open.error);
            open.onsuccess = () => resolve(open.result);
        });
        const letGo = fake.holdUp(HOST_TABLES_DB);
        const opens = vi.spyOn(fake.idb, "open");
        const t = backend("app", "T");
        const said: string[] = [];
        const say = (call: Promise<unknown>) => void call.then(() => said.push("answered"), (e: Error) => said.push(e.message));
        say(t.get(bytes(1)));
        await turns();
        say(t.put([[bytes(1), bytes(2)]]));
        await turns();
        const heldUp = [[...said], opens.mock.calls.length, fake.version(HOST_TABLES_DB), fake.connections(HOST_TABLES_DB)];
        // The other connection closes: the open goes on, the step runs, and its connection arrives.
        old.close();
        letGo();
        await turns();
        const arrived = [fake.version(HOST_TABLES_DB), fake.connections(HOST_TABLES_DB), opens.mock.calls.length];
        const after = await t.put([[bytes(1), bytes(2)]]).then(() => t.get(bytes(1))).catch((e: Error) => e.message);
        const words = "what the apps saved on this device could not be opened: it is still open elsewhere in this browser (close the other tabs of this network and load this page again, then try again)";
        expect([heldUp, arrived, after, opens.mock.calls.length, fake.connections(HOST_TABLES_DB)]).toEqual([
            [[words, words], 1, 1, 1], [2, 0, 1], bytes(2), 2, 1,
        ]);
    });

    // THAT FAILURE IS OF A KIND OF ITS OWN (`OpenHeldUp`): a caller of the host's tells it by what it is, without
    // reading its words. TO WHOEVER DOES NOT ASK IT IS AN ERROR LIKE ANY OTHER: what it says of itself as a text is
    // "Error: " and its words, as of a plain one (a plugin's table call is handed the words alone: host.ts).
    it("the failure of an open that is held up is of its own kind, and an Error like any other in what it says of itself", async () => {
        const { backend, fake } = device();
        // A database as version 1 had it, and a connection to it that stays open.
        await new Promise<IDBDatabase>((resolve, reject) => {
            const open = fake.idb.open(HOST_TABLES_DB, 1);
            open.onupgradeneeded = () => open.result.createObjectStore("rows");
            open.onerror = () => reject(open.error);
            open.onsuccess = () => resolve(open.result);
        });
        fake.holdUp(HOST_TABLES_DB);
        const failed: unknown = await backend("app", "T").get(bytes(1)).catch((e: unknown) => e);
        expect([failed instanceof OpenHeldUp, failed instanceof Error, String(failed)]).toEqual([true, true, `Error: ${(failed as Error).message}`]);
    });
});
