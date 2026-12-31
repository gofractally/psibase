// The table layer keeps page.rs's and store.rs's rules: these are the cases
// of rust/psibase_client_plugin/src/page.rs's own tests, and the writes'.
import { describe, expect, it } from "vitest";

import { createTableStore, memoryBackend, pageOf } from "./tables";

const rows = (n: number): [string, string][] =>
    Array.from({ length: n }, (_, i) => [i.toString(16).padStart(2, "0"), `v${i}`]);
const first = (n: number, after: string | null = null) => ({ first: n, after, last: null, before: null });
const last = (n: number, before: string | null = null) => ({ first: null, after: null, last: n, before });
const nodes = (c: { edges: { node: string }[] }) => c.edges.map((e) => e.node);

describe("pageOf", () => {
    it("forward pages cover the list once", () => {
        const m = rows(7);
        const a = pageOf(m, first(3));
        expect(nodes(a)).toEqual(["v0", "v1", "v2"]);
        expect([a.pageInfo.hasNextPage, a.pageInfo.hasPreviousPage]).toEqual([true, false]);
        const b = pageOf(m, first(3, a.pageInfo.endCursor));
        expect(nodes(b)).toEqual(["v3", "v4", "v5"]);
        expect([b.pageInfo.hasNextPage, b.pageInfo.hasPreviousPage]).toEqual([true, true]);
        const c = pageOf(m, first(3, b.pageInfo.endCursor));
        expect(nodes(c)).toEqual(["v6"]);
        expect([c.pageInfo.hasNextPage, c.pageInfo.hasPreviousPage]).toEqual([false, true]);
    });
    it("backward pages come in the list's order, from its end", () => {
        const m = rows(7);
        const a = pageOf(m, last(3));
        expect(nodes(a)).toEqual(["v4", "v5", "v6"]);
        expect([a.pageInfo.hasNextPage, a.pageInfo.hasPreviousPage]).toEqual([false, true]);
        const b = pageOf(m, last(3, a.pageInfo.startCursor));
        expect(nodes(b)).toEqual(["v1", "v2", "v3"]);
        expect([b.pageInfo.hasNextPage, b.pageInfo.hasPreviousPage]).toEqual([true, true]);
    });
    it("an empty table and a crossed window are an empty page", () => {
        expect(pageOf([], first(5)).edges).toEqual([]);
        expect(pageOf(rows(5), { first: 5, after: "03", last: null, before: "02" }).edges).toEqual([]);
    });
    it("never gives more than 100 rows, whatever is asked", () => {
        expect(pageOf(rows(150), first(1000)).edges.length).toBe(100);
        expect(pageOf(rows(150), first(1000)).pageInfo.hasNextPage).toBe(true);
    });
    it("refuses what is not a cursor, and first with last", () => {
        expect(() => pageOf(rows(3), first(1, "zz"))).toThrow();
        expect(() => pageOf(rows(3), { first: 1, after: null, last: 1, before: null })).toThrow();
    });
});

describe("a table store", () => {
    const write = (table: string, key: string, value: string | null, expect?: string | null) => ({
        table,
        key,
        value,
        check: expect !== undefined,
        expect: expect ?? null,
    });
    it("applies a group of writes whole, or not at all", async () => {
        const store = createTableStore("alice", memoryBackend());
        expect(await store.apply("app", [write("T", "01", "aa"), write("U", "02", "bb")])).toBe(true);
        // The second write's check fails: the first is not applied either.
        expect(await store.apply("app", [write("T", "01", "cc"), write("U", "02", "dd", "zz")])).toBe(false);
        expect(await store.get("app", "T", "01")).toBe("aa");
        // A check for "no row" and a removal.
        expect(await store.apply("app", [write("T", "09", "ee", null), write("U", "02", null, "bb")])).toBe(true);
        expect(await store.get("app", "U", "02")).toBe(null);
        expect(nodes(await store.range("app", "T", first(10)))).toEqual(["aa", "ee"]);
    });
    it("rejects a batch across independent adapters before either one is written", async () => {
        const store = createTableStore("alice", memoryBackend());
        const other = memoryBackend()("app", "Bound");
        store.bind("app", "Bound", other);
        await expect(store.apply("app", [write("T", "01", "aa"), write("Bound", "02", "bb")])).rejects.toThrow(/atomic/);
        expect(await store.get("app", "T", "01")).toBeNull();
        expect(await other.get("02")).toBeNull();
    });
    it("keeps one app's tables from another's, and a bound table where its adapter says", async () => {
        const store = createTableStore("alice", memoryBackend());
        await store.apply("one", [write("T", "01", "aa")]);
        expect(await store.get("two", "T", "01")).toBe(null);
        const elsewhere = new Map<string, string>([["07", "legacy"]]);
        store.bind("one", "Bound", {
            rows: async () => [...elsewhere],
            get: async (k) => elsewhere.get(k) ?? null,
            put: async (changes) => {
                for (const [k, v] of changes) {
                    if (v === null) elsewhere.delete(k);
                    else elsewhere.set(k, v);
                }
            },
        });
        expect(await store.get("one", "Bound", "07")).toBe("legacy");
        await store.apply("one", [write("Bound", "08", "new", null)]);
        expect([...elsewhere.keys()]).toEqual(["07", "08"]);
    });
});
