// The host's own records over a `RowStore` (hostdb-records.ts): standing
// permissions and plugin tables as rows of the node's `hostdb`, against the
// fake node (hostdb-fake.ts), directly and over a port (hostdb-port.ts).
// Not used on bytemaster/head: there both stay in IndexedDB.
import { webcrypto } from "node:crypto";
import { describe, expect, it } from "vitest";

import { fakeHostDb } from "./hostdb-fake";
import { type RowsAnswer, type RowsAsk, remoteRows, serveRows } from "./hostdb-port";
import { CAS_ROUNDS, MOST_TABLES_PER_APP, MOST_VOUCHES_PER_USER, clearEverywhere, decodeTable, encodeTable, hostRecords, sealerOf } from "./hostdb-records";
import { MOST_PLAIN_BYTES, type RowStore, nodeRows } from "./hostdb-rows";
import { subtle, writer } from "./reader-test-stores";
import type { Port } from "./remote";
import type { Write } from "./tables";

const KEY = () => new Uint8Array(32).fill(7);
const KEY_TEXT = Buffer.alloc(32, 7).toString("base64url");
const random = (bytes: Uint8Array) => webcrypto.getRandomValues(bytes);
const CHAIN = "CHAIN";
const put = (table: string, key: string, value: string | null, check?: string | null): Write => ({ table, key, value, check: check !== undefined, expect: check ?? null });

/** A started browser (device minted), the node, and the host's records in it. `via`: wraps the store (to make it fail, or to count). */
const world = async (via: (rows: RowStore) => RowStore = (rows) => rows) => {
    const node = fakeHostDb();
    const browser = node.browser();
    await browser.mint();
    node.seen.length = 0;
    const rows = nodeRows(browser.fetch, node.url);
    const sealer = await sealerOf(KEY(), subtle, random);
    const host = () => hostRecords(via(rows), sealer, () => 1_700_000_000_000);
    return { node, browser, rows, sealer, host, records: host(), device: browser.device()!, held: () => node.rowsOf(browser.device()) };
};
const rejects = async (run: Promise<unknown>) => {
    try {
        await run;
    } catch (e) {
        return (e as Error).message;
    }
    throw new Error("it did not fail");
};

describe("the sealing is the legacy store's", () => {
    it("names and seals as the legacy writer does: each opens the other's rows; the client key's bytes are zeroed", async () => {
        const key = KEY();
        const sealer = await sealerOf(key, subtle, random);
        expect([...key].every((b) => b === 0)).toBe(true);
        const legacy = await writer(KEY_TEXT);
        expect(await sealer.nameOf("non-trx:host:host-index")).toBe(await legacy.name("non-trx:host:host-index"));
        const [name, sealed] = await legacy.seal("non-trx:host:x:y", Uint8Array.from([1, 2, 3]));
        expect(await sealer.open(name, Buffer.from(sealed, "base64"))).toEqual(Uint8Array.from([1, 2, 3]));
        const mine = await sealer.seal(name, Uint8Array.from([4, 5]));
        expect(mine.length).toBe(2 + 28);
        expect(await sealer.open(name, mine)).toEqual(Uint8Array.from([4, 5]));
        // Moved to another name, or changed: it does not open.
        expect(await sealer.open(await sealer.nameOf("another"), mine)).toBeUndefined();
        expect(await sealer.open(name, mine.map((b, i) => (i === 20 ? b ^ 1 : b)))).toBeUndefined();
        await expect(sealerOf(new Uint8Array(31), subtle, random)).rejects.toThrow(/32 bytes/);
    });
    it("a table's bytes: sorted by key, read strictly", () => {
        const bytes = encodeTable([
            ["bb", "02"],
            ["aa", ""],
        ]);
        expect([...bytes]).toEqual([1, 1, 0, 0, 0, 0xaa, 0, 0, 0, 0, 1, 0, 0, 0, 0xbb, 1, 0, 0, 0, 2]);
        expect(decodeTable(bytes)).toEqual([
            ["aa", ""],
            ["bb", "02"],
        ]);
        expect(decodeTable(encodeTable([]))).toEqual([]);
        expect(decodeTable(new Uint8Array(0))).toBeUndefined();
        expect(decodeTable(Uint8Array.from([2]))).toBeUndefined();
        expect(decodeTable(bytes.subarray(0, bytes.length - 1))).toBeUndefined();
        // Not ascending, or a key twice.
        expect(decodeTable(Uint8Array.from([1, 1, 0, 0, 0, 0xbb, 0, 0, 0, 0, 1, 0, 0, 0, 0xaa, 0, 0, 0, 0]))).toBeUndefined();
        expect(decodeTable(Uint8Array.from([1, 1, 0, 0, 0, 0xaa, 0, 0, 0, 0, 1, 0, 0, 0, 0xaa, 0, 0, 0, 0]))).toBeUndefined();
        expect(() => encodeTable([["xyz", "00"]])).toThrow(/not bytes as hex/);
    });
});

describe("standing permissions as rows: a record missing or unopenable is never a grant", () => {
    it("put, has, remove; said again, nothing changes; another user, service or app is another record", async () => {
        const { records, held } = await world();
        const v = records.vouches;
        expect(await v.has(CHAIN, "alice", "tokens2", "shop")).toBe(false);
        await v.put(CHAIN, "alice", "tokens2", "shop");
        expect(await v.has(CHAIN, "alice", "tokens2", "shop")).toBe(true);
        expect(await v.has(CHAIN, "bob", "tokens2", "shop")).toBe(false);
        expect(await v.has(CHAIN, "alice", "shop", "tokens2")).toBe(false);
        expect(await v.has(CHAIN, "alice", "tokens2", "other")).toBe(false);
        // The vouch and the index: two rows, written in one batch.
        expect(held().size).toBe(2);
        const before = [...held()].map(([k, value]) => [k, [...value]]);
        await v.put(CHAIN, "alice", "tokens2", "shop");
        expect([...held()].map(([k, value]) => [k, [...value]])).toEqual(before);
        await v.remove(CHAIN, "alice", "tokens2", "shop");
        expect(await v.has(CHAIN, "alice", "tokens2", "shop")).toBe(false);
        // The last row gone, the index goes too: nothing of the host is left.
        expect(held().size).toBe(0);
        await v.remove(CHAIN, "alice", "tokens2", "shop");
    });
    it("the row is sealed under its own name: 44 bytes, opens to the marker, and nothing in it or its name is readable", async () => {
        const { records, held, sealer } = await world();
        await records.vouches.put(CHAIN, "alice", "tokens2", "shop");
        const name = await sealer.nameOf("non-trx:host:host-vouch:alice:tokens2:shop");
        const sealed = held().get(name)!;
        expect(sealed.length).toBe(16 + 28);
        expect(Buffer.from((await sealer.open(name, sealed))!.subarray(0, 6)).toString()).toBe("hvouch");
        expect(Buffer.from(sealed).toString("latin1")).not.toMatch(/alice|tokens2|shop|hvouch/);
    });
    it("NOT standing: 401, any status, a failed request, a deferred row, a row that does not open, a row moved from another name, another content", async () => {
        const { node, records, held, sealer, device, browser } = await world();
        const v = records.vouches;
        await v.put(CHAIN, "alice", "tokens2", "shop");
        await v.put(CHAIN, "alice", "tokens2", "other");
        const has = () => v.has(CHAIN, "alice", "tokens2", "shop");
        expect(await has()).toBe(true);
        for (const fault of [401, 403, 404, 500, "network"] as const) {
            node.fail(fault);
            expect(await has()).toBe(false);
        }
        const name = await sealer.nameOf("non-trx:host:host-vouch:alice:tokens2:shop");
        const good = held().get(name)!;
        // The vouch for another app, put under this one's name (a copy by whoever can write the device's rows).
        node.put(device, name, held().get(await sealer.nameOf("non-trx:host:host-vouch:alice:tokens2:other"))!);
        expect(await has()).toBe(false);
        node.put(device, name, good.map((b, i) => (i === 30 ? b ^ 1 : b)));
        expect(await has()).toBe(false);
        node.put(device, name, new Uint8Array(0));
        expect(await has()).toBe(false);
        // Sealed rightly, under the right name, and not a vouch.
        node.put(device, name, await sealer.seal(name, new Uint8Array(16)));
        expect(await has()).toBe(false);
        node.put(device, name, good);
        expect(await has()).toBe(true);
        // The device cookie gone (cleared, or lapsed): not standing.
        browser.jar.clear();
        expect(await has()).toBe(false);
        // A deferred row.
        const deferring = hostRecords({ kind: "node", read: async (keys) => ({ ok: true, device: "known", rows: keys.map(() => ({ state: "unanswered", why: "deferred" })) }), batch: async () => ({ ok: true }) }, sealer);
        expect(await deferring.vouches.has(CHAIN, "alice", "tokens2", "shop")).toBe(false);
    });
    it("a vouch that cannot be stored FAILS, and nothing is granted; a failed unvouch fails and the vouch is still there", async () => {
        const { node, records, held } = await world();
        const v = records.vouches;
        for (const fault of [500, "network", 401] as const) {
            node.fail(fault);
            expect(await rejects(v.put(CHAIN, "alice", "tokens2", "shop"))).toMatch(/^unavailable: /);
            expect(held().size).toBe(0);
            expect(await v.has(CHAIN, "alice", "tokens2", "shop")).toBe(false);
        }
        await v.put(CHAIN, "alice", "tokens2", "shop");
        node.fail(500);
        expect(await rejects(v.remove(CHAIN, "alice", "tokens2", "shop"))).toMatch(/^unavailable: /);
        expect(await v.has(CHAIN, "alice", "tokens2", "shop")).toBe(true);
    });
    it("a write whose BATCH is refused says `not-stored`, and is not tried again", async () => {
        let batches = 0;
        const { records, held } = await world((rows) => ({ ...rows, batch: async () => (++batches, { ok: false, conflict: false, why: "the node answered 500", status: 500 }) }));
        expect(await rejects(records.vouches.put(CHAIN, "alice", "tokens2", "shop"))).toBe("not-stored: the device's records could not be written: the node answered 500");
        expect(batches).toBe(1);
        expect(held().size).toBe(0);
    });
    it(`at most ${MOST_VOUCHES_PER_USER} for one user: one more is refused, another user's is not, and saying one again is not`, async () => {
        const { records } = await world();
        const v = records.vouches;
        for (let i = 0; i < MOST_VOUCHES_PER_USER; ++i) await v.put(CHAIN, "alice", "tokens2", `app${i}`);
        expect(await rejects(v.put(CHAIN, "alice", "tokens2", "onemore"))).toMatch(/^refused: more than 64 standing permissions/);
        expect(await v.has(CHAIN, "alice", "tokens2", "onemore")).toBe(false);
        await v.put(CHAIN, "alice", "tokens2", "app3");
        await v.put(CHAIN, "bob", "tokens2", "onemore");
        await v.remove(CHAIN, "alice", "tokens2", "app0");
        await v.put(CHAIN, "alice", "tokens2", "onemore");
        expect(await v.has(CHAIN, "alice", "tokens2", "onemore")).toBe(true);
    }, 30_000);
});

describe("a plugin's tables as rows: one row for each table", () => {
    it("apply, get, range: as the tables in IndexedDB answer", async () => {
        const { records, held } = await world();
        const t = records.tables("alice");
        expect(await t.get("tokens2", "Watched", "01")).toBeNull();
        expect((await t.range("tokens2", "Watched", { first: 10, after: null, last: null, before: null })).edges).toEqual([]);
        expect(await t.apply("tokens2", [put("Watched", "02", "bb"), put("Watched", "01", "aa"), put("Asked", "09", "cc")])).toBe(true);
        expect(await t.get("tokens2", "Watched", "01")).toBe("aa");
        expect(await t.get("tokens2", "Asked", "09")).toBe("cc");
        expect((await t.range("tokens2", "Watched", { first: 10, after: null, last: null, before: null })).edges).toEqual([
            { node: "aa", cursor: "01" },
            { node: "bb", cursor: "02" },
        ]);
        expect((await t.range("tokens2", "Watched", { first: 1, after: "01", last: null, before: null })).edges).toEqual([{ node: "bb", cursor: "02" }]);
        // Two tables and the index: three rows. Another user's and another app's tables are other rows.
        expect(held().size).toBe(3);
        expect(await records.tables("bob").get("tokens2", "Watched", "01")).toBeNull();
        expect(await t.get("profiles", "Watched", "01")).toBeNull();
        // A removal; a table emptied is no row.
        expect(await t.apply("tokens2", [put("Watched", "01", null), put("Watched", "02", null)])).toBe(true);
        expect(await t.get("tokens2", "Watched", "02")).toBeNull();
        expect(held().size).toBe(2);
        expect(await t.apply("tokens2", [put("Asked", "09", null)])).toBe(true);
        expect(held().size).toBe(0);
    });
    it("the plugin's own checks are made on what the store holds NOW; a failed check answers false and writes nothing", async () => {
        const { node, records, held } = await world();
        const t = records.tables("alice");
        await t.apply("tokens2", [put("Standing", "01", "aa")]);
        const before = [...held()].map(([k, value]) => [k, [...value]]);
        node.seen.length = 0;
        expect(await t.apply("tokens2", [put("Standing", "01", "bb", "zz")])).toBe(false);
        expect(await t.apply("tokens2", [put("Standing", "02", "bb", "aa")])).toBe(false);
        expect(await t.apply("tokens2", [put("Watched", "01", "bb"), put("Standing", "01", "bb", null)])).toBe(false);
        expect([...held()].map(([k, value]) => [k, [...value]])).toEqual(before);
        expect(node.seen.filter((s) => s.method === "POST")).toEqual([]);
        expect(await t.apply("tokens2", [put("Standing", "01", "bb", "aa"), put("Standing", "02", "cc", null)])).toBe(true);
        expect(await t.get("tokens2", "Standing", "01")).toBe("bb");
    });
    it("one read and one batch for an apply over several tables, all or none", async () => {
        const { node, records, held, rows, sealer } = await world();
        const t = records.tables("alice");
        await t.apply("tokens2", [put("A", "01", "aa")]);
        node.seen.length = 0;
        await t.apply("tokens2", [put("A", "02", "bb"), put("B", "01", "cc"), put("C", "01", "dd")]);
        expect(node.seen.map((s) => [s.method, s.path.split("?")[0], s.status])).toEqual([
            ["GET", "/kv/read", 200],
            ["POST", "/kv/batch", 204],
        ]);
        // The batch refused by the node: none of the tables changed, and it is said as not stored.
        const before = [...held()].map(([k, value]) => [k, [...value]]);
        const refused = hostRecords({ kind: "node", read: (keys) => rows.read(keys), batch: (ops) => (node.fail(500), rows.batch(ops)) }, sealer);
        expect(await rejects(refused.tables("alice").apply("tokens2", [put("A", "03", "ee"), put("D", "01", "ff")]))).toMatch(/^not-stored: /);
        expect([...held()].map(([k, value]) => [k, [...value]])).toEqual(before);
    });
    it(`a table over ${MOST_PLAIN_BYTES} bytes: apply REFUSES before anything is sent, and the table is as it was`, async () => {
        const { node, records } = await world();
        const t = records.tables("alice");
        // 1 (version) + 8 (two lengths) + 1 (key) + the row: exactly the bound.
        const fits = "ab".repeat(MOST_PLAIN_BYTES - 10);
        expect(await t.apply("tokens2", [put("Big", "01", fits)])).toBe(true);
        node.seen.length = 0;
        expect(await rejects(t.apply("tokens2", [put("Big", "01", `${fits}00`)]))).toBe(`too-large: the table Big would be over ${MOST_PLAIN_BYTES} bytes on this device; nothing was stored`);
        expect(await rejects(t.apply("tokens2", [put("Small", "01", "aa"), put("Big", "02", "")]))).toMatch(/^too-large: /);
        expect(node.seen.filter((s) => s.method === "POST")).toEqual([]);
        expect(await t.get("tokens2", "Big", "01")).toBe(fits);
        expect(await t.get("tokens2", "Small", "01")).toBeNull();
    });
    it("a table that cannot be read FAILS the call: it is never empty for a read, and is not overwritten", async () => {
        const { node, records, held, sealer, device } = await world();
        const t = records.tables("alice");
        await t.apply("tokens2", [put("Standing", "01", "aa")]);
        const name = await sealer.nameOf("non-trx:host:host-table:alice:tokens2:Standing");
        const good = held().get(name)!;
        const page = { first: 10, after: null, last: null, before: null };
        const allFail = async (how: string) => {
            expect(await rejects(t.get("tokens2", "Standing", "01")), how).toMatch(/^unavailable: /);
            expect(await rejects(t.range("tokens2", "Standing", page)), how).toMatch(/^unavailable: /);
            expect(await rejects(t.apply("tokens2", [put("Standing", "02", "bb")])), how).toMatch(/^unavailable: /);
        };
        for (const fault of [401, 500, "network"] as const) {
            for (let i = 0; i < 3; ++i) node.fail(fault);
            await allFail(String(fault));
        }
        node.put(device, name, good.map((b, i) => (i === 14 ? b ^ 1 : b)));
        await allFail("does not open");
        expect([...held().get(name)!]).not.toEqual([...good]);
        node.put(device, name, await sealer.seal(name, Uint8Array.from([9, 9])));
        await allFail("another layout");
        node.put(device, name, good);
        expect(await t.get("tokens2", "Standing", "01")).toBe("aa");
    });
    it(`at most ${MOST_TABLES_PER_APP} tables of one app for one user: a ninth is refused`, async () => {
        const { records } = await world();
        const t = records.tables("alice");
        for (let i = 0; i < MOST_TABLES_PER_APP; ++i) await t.apply("tokens2", [put(`T${i}`, "01", "aa")]);
        expect(await rejects(t.apply("tokens2", [put("T8", "01", "aa")]))).toMatch(/^refused: more than 8 tables/);
        expect(await t.get("tokens2", "T8", "01")).toBeNull();
        // Another app, another user: their own eight. One emptied makes room.
        expect(await t.apply("profiles", [put("T8", "01", "aa")])).toBe(true);
        expect(await records.tables("bob").apply("tokens2", [put("T8", "01", "aa")])).toBe(true);
        expect(await t.apply("tokens2", [put("T0", "01", null), put("T8", "01", "aa")])).toBe(true);
    });
});

describe("compare-and-swap is the only exclusion", () => {
    /** A store that lets `between` run after a read and before the batch that follows it, `times` times. */
    const racing = (rows: RowStore, between: () => Promise<unknown>, times: number): RowStore & { batches: number } => {
        const store = {
            kind: "node" as const,
            batches: 0,
            read: (keys: string[]) => rows.read(keys),
            batch: async (ops: Parameters<RowStore["batch"]>[0]) => {
                ++store.batches;
                if (times-- > 0) await between();
                return rows.batch(ops);
            },
        };
        return store;
    };
    it("another host writes the table between this host's read and its write: read again, decided again, both rows kept", async () => {
        const { rows, sealer, records } = await world();
        const other = records.tables("alice");
        let n = 0;
        const store = racing(rows, () => other.apply("tokens2", [put("Standing", `0${++n}`, "0f")]), 1);
        const mine = hostRecords(store, sealer).tables("alice");
        expect(await mine.apply("tokens2", [put("Standing", "aa", "01")])).toBe(true);
        expect(store.batches).toBe(2);
        expect((await mine.range("tokens2", "Standing", { first: 10, after: null, last: null, before: null })).edges.map((e) => e.cursor)).toEqual(["01", "aa"]);
    });
    it("the plugin's check is evaluated again on the fresh copy: it passed on the old one, fails on the new one, apply answers false", async () => {
        const { rows, sealer, records } = await world();
        const other = records.tables("alice");
        await other.apply("tokens2", [put("Standing", "01", "05")]);
        // "spent so far" is 05 when read; another host makes it 09 before this one writes 07.
        const store = racing(rows, () => other.apply("tokens2", [put("Standing", "01", "09", "05")]), 1);
        const mine = hostRecords(store, sealer).tables("alice");
        expect(await mine.apply("tokens2", [put("Standing", "01", "07", "05")])).toBe(false);
        expect(await other.get("tokens2", "Standing", "01")).toBe("09");
    });
    it(`still written elsewhere after ${CAS_ROUNDS} rounds: the call fails as busy, having stored nothing of its own`, async () => {
        const { rows, sealer, records } = await world();
        const other = records.tables("alice");
        let n = 0;
        // (Each time a row of the table AND a table never written before: the index changes too.)
        const store = racing(rows, () => other.apply("tokens2", [put("Standing", `0${++n}`, "0f"), put(`New${n}`, "01", "0f")]), 99);
        const mine = hostRecords(store, sealer);
        expect(await rejects(mine.tables("alice").apply("tokens2", [put("Standing", "aa", "01")]))).toMatch(/^busy: /);
        expect(store.batches).toBe(CAS_ROUNDS);
        expect(await other.get("tokens2", "Standing", "aa")).toBeNull();
        expect(await rejects(mine.vouches.put(CHAIN, "alice", "tokens2", "shop"))).toMatch(/^busy: /);
        expect(store.batches).toBe(2 * CAS_ROUNDS);
    });
    it("two hosts apply at once to one table with the same check: exactly one wins the first round, and only one in the end", async () => {
        const { rows, sealer } = await world();
        const a = hostRecords(rows, sealer).tables("alice");
        const b = hostRecords(rows, sealer).tables("alice");
        await a.apply("tokens2", [put("Standing", "01", "00")]);
        const results = await Promise.all([a.apply("tokens2", [put("Standing", "01", "0a", "00")]), b.apply("tokens2", [put("Standing", "01", "0b", "00")])]);
        expect(results.filter(Boolean).length).toBe(1);
        expect(await a.get("tokens2", "Standing", "01")).toBe(results[0] ? "0a" : "0b");
    });
    it("two hosts write DIFFERENT new tables at once: both are stored and both are in the index (the index row is swapped too)", async () => {
        const { rows, sealer, records, held } = await world();
        const a = hostRecords(rows, sealer).tables("alice");
        const b = hostRecords(rows, sealer).tables("alice");
        expect(await Promise.all([a.apply("tokens2", [put("A", "01", "aa")]), b.apply("profiles", [put("B", "01", "bb")])])).toEqual([true, true]);
        expect(held().size).toBe(3);
        expect(await records.clear()).toEqual({ ok: true, removed: 2 });
        expect(held().size).toBe(0);
    });
    it("a row read and not written is still checked: a write decided on table A's content does not pass if A changed", async () => {
        const { rows, sealer, records } = await world();
        const other = records.tables("alice");
        await other.apply("tokens2", [put("A", "01", "aa")]);
        const store = racing(rows, () => other.apply("tokens2", [put("A", "01", "zz".replace(/z/g, "f"))]), 1);
        const mine = hostRecords(store, sealer).tables("alice");
        // "write B only if A[01] is aa": A changes meanwhile; decided again, the check fails.
        expect(await mine.apply("tokens2", [{ table: "A", key: "01", value: "aa", check: true, expect: "aa" }, put("B", "01", "bb")])).toBe(false);
        expect(await other.get("tokens2", "B", "01")).toBeNull();
    });
});

describe("the index, and signing out of the browser", () => {
    it("no row without its name in the index, written in the SAME batch as the row's first write", async () => {
        const { node, records, held, sealer } = await world();
        await records.vouches.put(CHAIN, "alice", "tokens2", "shop");
        const batches = node.seen.filter((s) => s.method === "POST");
        expect(batches.length).toBe(1);
        const index = held().get(await sealer.nameOf("non-trx:host:host-index"))!;
        const plain = (await sealer.open(await sealer.nameOf("non-trx:host:host-index"), index))!;
        expect(plain[0]).toBe(1);
        expect(JSON.parse(Buffer.from(plain.subarray(1)).toString())).toEqual(["host-vouch:alice:tokens2:shop"]);
        // A later write of the same table does not touch the index.
        await records.tables("alice").apply("tokens2", [put("A", "01", "aa")]);
        const again = held().get(await sealer.nameOf("non-trx:host:host-index"))!;
        await records.tables("alice").apply("tokens2", [put("A", "02", "bb")]);
        expect([...held().get(await sealer.nameOf("non-trx:host:host-index"))!]).toEqual([...again]);
    });
    it("an index that does not open is not an empty index: nothing is written past it, and clear says the rows remain", async () => {
        const { node, records, held, sealer, device } = await world();
        await records.vouches.put(CHAIN, "alice", "tokens2", "shop");
        const name = await sealer.nameOf("non-trx:host:host-index");
        node.put(device, name, held().get(name)!.map((b, i) => (i === 13 ? b ^ 1 : b)));
        expect(await rejects(records.vouches.put(CHAIN, "alice", "tokens2", "other"))).toMatch(/^unavailable: .*list of the host's records does not read/);
        expect(await rejects(records.tables("alice").apply("tokens2", [put("A", "01", "aa")]))).toMatch(/^unavailable: /);
        expect(await records.clear()).toEqual({ ok: false, why: "the device's list of the host's records does not read" });
        expect(held().size).toBe(2);
        // The vouch itself still reads (it is found by its own name, not by the index).
        expect(await records.vouches.has(CHAIN, "alice", "tokens2", "shop")).toBe(true);
    });
    it("clear removes every row the index names and the index: vouches and tables of every user and app; the legacy path's rows stay", async () => {
        const { node, records, held, device } = await world();
        const legacy = "c".repeat(64);
        node.put(device, legacy, new Uint8Array(40));
        await records.vouches.put(CHAIN, "alice", "tokens2", "shop");
        await records.vouches.put(CHAIN, "bob", "tokens2", "shop");
        await records.tables("alice").apply("tokens2", [put("Standing", "01", "aa"), put("Watched", "01", "bb")]);
        await records.tables("bob").apply("profiles", [put("Permission", "01", "aa")]);
        expect(held().size).toBe(1 + 5 + 1);
        expect(await records.clear()).toEqual({ ok: true, removed: 5 });
        expect([...held().keys()]).toEqual([legacy]);
        expect(await records.vouches.has(CHAIN, "alice", "tokens2", "shop")).toBe(false);
        expect(await records.tables("alice").get("tokens2", "Standing", "01")).toBeNull();
        expect(await records.clear()).toEqual({ ok: true, removed: 0 });
    });
    it("clear with more rows than one batch takes: all go, the index last", async () => {
        const { node, records, held } = await world();
        for (let i = 0; i < 9; ++i) for (let j = 0; j < 8; ++j) await records.tables(`user${i}`).apply("tokens2", [put(`T${j}`, "01", "aa")]);
        expect(held().size).toBe(73);
        node.seen.length = 0;
        expect(await records.clear()).toEqual({ ok: true, removed: 72 });
        expect(node.seen.filter((s) => s.method === "POST").length).toBe(2);
        expect(held().size).toBe(0);
    }, 30_000);
    it("a host writes a row while the browser is being signed out: the index it added to is read again and that row goes too", async () => {
        const { rows, sealer, records, held } = await world();
        await records.vouches.put(CHAIN, "alice", "tokens2", "shop");
        let raced = false;
        const store: RowStore = {
            kind: "node",
            read: (keys) => rows.read(keys),
            batch: async (ops) => {
                if (!raced) {
                    raced = true;
                    await records.tables("alice").apply("tokens2", [put("Late", "01", "aa")]);
                }
                return rows.batch(ops);
            },
        };
        expect(await hostRecords(store, sealer).clear()).toEqual({ ok: true, removed: 2 });
        expect(held().size).toBe(0);
    });
    it("a node that fails: clear never throws and says the rows remain; `clearEverywhere` still clears this browser and says so", async () => {
        const { node, records, held, rows, sealer } = await world();
        await records.vouches.put(CHAIN, "alice", "tokens2", "shop");
        for (const fault of [500, 401, "network"] as const) {
            node.fail(fault);
            expect(await records.clear()).toMatchObject({ ok: false });
        }
        let local = 0;
        // The index is read; the batch that removes is refused.
        const refused = hostRecords({ kind: "node", read: (keys) => rows.read(keys), batch: (ops) => (node.fail(500), rows.batch(ops)) }, sealer);
        expect(await clearEverywhere(refused.clear, async () => void ++local)).toEqual({ ok: false, why: "the node answered 500" });
        expect(local).toBe(1);
        expect(held().size).toBe(2);
        node.fail(500);
        expect(await clearEverywhere(records.clear, async () => void ++local)).toEqual({ ok: false, why: "unavailable: the device's records could not be read: the node answered 500" });
        expect(local).toBe(2);
        expect(await clearEverywhere(async () => Promise.reject(new Error("thrown")), async () => void ++local)).toEqual({ ok: false, why: "thrown" });
        expect(local).toBe(3);
        // And when the node answers: the rows go first, then this browser's.
        const order: string[] = [];
        expect(await clearEverywhere(async () => (order.push("node"), records.clear()), async () => void order.push("local"))).toEqual({ ok: true, removed: 1 });
        expect(order).toEqual(["node", "local"]);
        expect(held().size).toBe(0);
    });
});

describe("the store over a port (a host in a worker asks a frame)", () => {
    const ports = () => {
        let toServer: ((m: RowsAsk) => void) | undefined;
        let toAsker: ((m: RowsAnswer) => void) | undefined;
        const crossed: (RowsAsk | RowsAnswer)[] = [];
        const server: Port<RowsAsk, RowsAnswer> = { post: (m) => void Promise.resolve().then(() => (crossed.push(structuredClone(m)), toAsker?.(m))), onMessage: (h) => (toServer = h) };
        const asker: Port<RowsAnswer, RowsAsk> = { post: (m) => void Promise.resolve().then(() => (crossed.push(structuredClone(m)), toServer?.(m))), onMessage: (h) => (toAsker = h) };
        return { server, asker, crossed, cut: () => (toServer = undefined) };
    };
    it("vouches and tables work through it as they do directly, and only sealed rows and names cross", async () => {
        const { rows, sealer, held } = await world();
        const { server, asker, crossed } = ports();
        serveRows(server, rows);
        const records = hostRecords(remoteRows(asker), sealer);
        await records.vouches.put(CHAIN, "alice", "tokens2", "shop");
        expect(await records.vouches.has(CHAIN, "alice", "tokens2", "shop")).toBe(true);
        expect(await records.tables("alice").apply("tokens2", [put("Standing", "01", "aa")])).toBe(true);
        expect(await records.tables("alice").get("tokens2", "Standing", "01")).toBe("aa");
        expect(held().size).toBe(3);
        const text = Buffer.from(JSON.stringify(crossed, (_, v) => (v instanceof Uint8Array ? Buffer.from(v).toString("latin1") : v))).toString("latin1");
        expect(text).not.toMatch(/alice|tokens2|shop|Standing|hvouch|host-index/);
        expect(crossed.every((m) => ["rows-read", "rows-batch", "rows-read-done", "rows-batch-done"].includes(m.t))).toBe(true);
    });
    it("a store that fails or throws behind the port is no answer / not stored on this side", async () => {
        const { node, rows, sealer } = await world();
        const { server, asker } = ports();
        serveRows(server, rows);
        const remote = remoteRows(asker);
        node.fail(500);
        expect(await remote.read(["a".repeat(64)])).toEqual({ ok: false, why: "the node answered 500", status: 500 });
        const thrower = ports();
        serveRows(thrower.server, { kind: "node", read: () => Promise.reject(new Error("boom")), batch: () => Promise.reject(new Error("boom")) });
        const thrown = remoteRows(thrower.asker);
        expect(await thrown.read([])).toEqual({ ok: false, why: "the store failed: boom" });
        expect(await thrown.batch([])).toEqual({ ok: false, conflict: false, why: "the store failed: boom" });
        expect(await hostRecords(thrown, sealer).vouches.has(CHAIN, "alice", "tokens2", "shop")).toBe(false);
    });
    it("the frame goes: what was asked is answered as NOT answered (never absent, never a conflict), and so is what is asked after", async () => {
        const { rows, sealer } = await world();
        const { server, asker, cut } = ports();
        serveRows(server, rows);
        const remote = remoteRows(asker);
        const records = hostRecords(remote, sealer);
        await records.vouches.put(CHAIN, "alice", "tokens2", "shop");
        cut();
        const pending = [remote.read(["a".repeat(64)]), remote.batch([{ key: "a".repeat(64), value: null }])] as const;
        const has = records.vouches.has(CHAIN, "alice", "tokens2", "shop");
        remote.gone();
        expect(await pending[0]).toMatchObject({ ok: false });
        expect(await pending[1]).toMatchObject({ ok: false, conflict: false });
        expect(await has).toBe(false);
        expect(await records.vouches.has(CHAIN, "alice", "tokens2", "shop")).toBe(false);
        expect(await rejects(records.tables("alice").apply("tokens2", [put("A", "01", "aa")]))).toMatch(/^unavailable: /);
    });
});
