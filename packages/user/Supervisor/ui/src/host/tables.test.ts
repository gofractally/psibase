// The table layer keeps page.rs's and store.rs's rules: these are the cases
// of rust/psibase_client_plugin/src/page.rs's own tests, and the writes'.
import { afterEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import { HOST_TABLES_DB, clearHostState } from "./storage-keys";
import { BytesMap, compareBytes, createTableStore, equalBytes, indexedDbBackend, memoryBackend, pageOf, type Connection, type Write } from "./tables";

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
    it("an empty table and a crossed window are an empty page", () => {
        expect(pageOf([], first(5)).pageInfo).toEqual({
            hasNextPage: false, hasPreviousPage: false, startCursor: bytes(), endCursor: bytes(),
        });
        expect(pageOf(rows(5), { first: 5, after: bytes(10), last: null, before: bytes(2) }).edges).toEqual([]);
    });
    it("never gives more than 100 rows, whatever is asked", () => {
        expect(pageOf(rows(150), first(1000)).edges.length).toBe(100);
        expect(pageOf(rows(150), first(1000)).pageInfo.hasNextPage).toBe(true);
    });
    it("refuses what is not a cursor, and first with last", () => {
        expect(() => pageOf(rows(3), first(1, "00" as unknown as Uint8Array))).toThrow();
        expect(() => pageOf(rows(3), { first: 1, after: null, last: 1, before: null })).toThrow();
    });
});

describe("a table store", () => {
    it("applies a group of writes whole, or not at all", async () => {
        const store = createTableStore("alice", memoryBackend());
        expect(await store.apply("app", [write("T", bytes(1), bytes(10)), write("U", bytes(2), bytes(11))])).toBe(true);
        expect(await store.apply("app", [write("T", bytes(1), bytes(12)), write("U", bytes(2), bytes(13), bytes(1))])).toBe(false);
        expect(await store.get("app", "T", bytes(1))).toEqual(bytes(10));
        expect(await store.apply("app", [write("T", bytes(9), bytes(), null), write("U", bytes(2), null, bytes(11))])).toBe(true);
        expect(await store.get("app", "U", bytes(2))).toBe(null);
        expect(nodes(await store.range("app", "T", first(10)))).toEqual([bytes(10), bytes()]);
        expect(await store.apply("app", [write("T", bytes(9), bytes(3), null)])).toBe(false);
        expect(await store.apply("app", [write("T", bytes(9), bytes(4), bytes()), write("T", bytes(9), null, bytes())])).toBe(true);
        expect(await store.get("app", "T", bytes(9))).toBeNull();
    });
    it("preserves empty keys and pages sliced binary cursors in both directions", async () => {
        const backend = memoryBackend();
        const store = createTableStore("alice", backend);
        await store.apply("app", keys.map((k) => write("T", k, k)).reverse());
        expect(nodes(await store.range("app", "T", first(10)))).toEqual(keys);
        expect(nodes(await store.range("app", "T", first(3, bytes())))).toEqual(keys.slice(1, 4));
        const end = bytes(10, 255, 255, 4).subarray(1, 3);
        expect(nodes(await store.range("app", "T", last(2, end)))).toEqual(keys.slice(-3, -1));
        const none = await store.range("app", "T", last(2, bytes()));
        expect(none.edges).toHaveLength(0);
        expect(none.pageInfo.hasNextPage).toBe(true);
        expect(await backend.tableNames("T")).toEqual([{ app: "app", table: "T" }]);
    });
    it("snapshots writes before the lock and returns isolated keys and values", async () => {
        const backend = memoryBackend();
        const store = createTableStore("alice", backend);
        const input = bytes(9, 2, 3, 4, 9);
        const saved = store.apply("app", [write("T", input.subarray(1, 2), input.subarray(2, 4))]);
        input.fill(0);
        expect(await saved).toBe(true);
        (await store.get("app", "T", bytes(2)))!.fill(1);
        const page = await store.range("app", "T", first(1));
        page.edges[0].node.fill(2);
        page.pageInfo.startCursor.fill(3);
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
        const result = store.range("one", "Bound", first(5, cursor));
        cursor.fill(10);
        expect(nodes(await result)).toEqual([bytes()]);
        (await store.get("one", "Bound", bytes(2)))!.fill(9);
        expect(nodes(await store.range("one", "Bound", first(5)))).toEqual([bytes(6), bytes()]);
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

    const observeReads = async () => {
        const context = device();
        const open = vi.spyOn(context.fake.idb, "open");
        await context.backend("app", "T").put(rows(3));
        const db = (open.mock.results[0].value as IDBOpenDBRequest).result;
        open.mockRestore();
        const transact = db.transaction.bind(db);
        return { ...context, transact, transactions: vi.spyOn(db, "transaction") };
    };

    it("shares a transaction across point reads and independent forward and reverse cursors", async () => {
        const { store, transactions } = await observeReads();
        const key = bytes(1);
        const reads = Promise.all([
            store.get("app", "T", key),
            store.range("app", "T", first(1, key)),
            store.range("app", "T", last(1, key)),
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
            store.range("app", "T", first(1)),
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
        expect(fake.keys(HOST_TABLES_DB, "rows")).toEqual([["chain", "alice", "app", "T", bytes(8).buffer]]);
        const result = await t.get(bytes(8));
        expect(result).toEqual(bytes(9));
        expect(result!.buffer.byteLength).toBe(1);
        result!.fill(4);
        expect(await backend.readBatch("app", [{ table: "T", key: bytes(8) }, { table: "U", key: bytes(8) }]))
            .toEqual([bytes(9), null]);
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
                expect(await store.range("app", "T", p)).toEqual(pageOf(sorted, p));
            }
        }
    });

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

    it("keeps discovery scoped by chain and user and still supports erasing just one app", async () => {
        const { backend, fake, store } = device();
        const carol = indexedDbBackend("chain", "carol", fake.idb);
        const elsewhere = indexedDbBackend("other", "alice", fake.idb);
        await store.apply("a", [write("B", bytes(), bytes()), write("T", bytes(1), bytes(2)), write("T", bytes(2), bytes(3))]);
        await store.apply("b", [write("Two", bytes(), bytes())]);
        await carol("c", "Third").put([[bytes(2), bytes(7)]]);
        await elsewhere("d", "Top").put([[bytes(3), bytes(8)]]);
        expect(await carol("a", "T").get(bytes(1))).toBeNull();
        expect(await elsewhere("a", "T").get(bytes(1))).toBeNull();
        expect(await backend.tableNames("T")).toEqual([{ app: "a", table: "T" }, { app: "b", table: "Two" }]);
        await clearHostState("a");
        expect(await backend.tableNames("")).toEqual([{ app: "b", table: "Two" }]);
        expect(await carol("c", "Third").get(bytes(2))).toEqual(bytes(7));
        expect(await elsewhere("d", "Top").get(bytes(3))).toEqual(bytes(8));
    });
});
