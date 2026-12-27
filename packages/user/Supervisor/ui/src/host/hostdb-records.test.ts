// The host's own records over a `RowStore` (hostdb-records.ts): standing
// permissions and plugin tables as rows of the node's `hostdb`, against the
// fake node (hostdb-fake.ts), directly and over a port (hostdb-port.ts).
// Not used on bytemaster/head: there both stay in IndexedDB.
import { webcrypto } from "node:crypto";
import { describe, expect, it } from "vitest";

import { bytes as byteString, list, optional, record, utf8 } from "../../../../../../external/psio/js/src/index";
import { fakeHostDb } from "./hostdb-fake";
import { type RowsAnswer, type RowsAsk, remoteRows, serveRows } from "./hostdb-port";
import { CAS_ROUNDS, MOST_TABLES_PER_APP, clearEverywhere, decodeTable, encodeTable, hostRecords, sealerOf } from "./hostdb-records";
import { MOST_PLAIN_BYTES, type RowStore, nodeRows } from "./hostdb-rows";
import { subtle, writer } from "./reader-test-stores";
import type { Port } from "./remote";
import type { Write } from "./tables";

const KEY = () => new Uint8Array(32).fill(7);
const KEY_TEXT = Buffer.alloc(32, 7).toString("base64url");
const random = (bytes: Uint8Array<ArrayBuffer>) => webcrypto.getRandomValues(bytes);
const bytes = (...data: number[]) => Uint8Array.of(...data);
const put = (table: string, key: Uint8Array, value: Uint8Array | null, check?: Uint8Array | null): Write => ({ table, key, value, check: check !== undefined, expect: check ?? null });

/** A started browser (device minted), the node, and the host's records in it. `via`: wraps the store (to make it fail, or to count). */
const world = async (via: (rows: RowStore) => RowStore = (rows) => rows) => {
    const node = fakeHostDb();
    const browser = node.browser();
    await browser.mint();
    node.seen.length = 0;
    const rows = nodeRows(browser.fetch, node.url);
    const sealer = await sealerOf(KEY(), subtle, random);
    const host = () => hostRecords(via(rows), sealer);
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
    it("a table's PSSZ bytes: sorted by key, read strictly", () => {
        const packed = encodeTable([[bytes(0xbb), bytes(2)], [bytes(0xaa), bytes()]]);
        expect([...packed]).toEqual([
            8, 0, 0, 0, 21, 0, 0, 0,
            8, 0, 0, 0, 8, 0, 0, 0, 9, 0, 0, 0, 0xaa,
            8, 0, 0, 0, 8, 0, 0, 0, 9, 0, 0, 0, 0xbb, 2,
        ]);
        expect(decodeTable(packed)).toEqual([[bytes(0xaa), bytes()], [bytes(0xbb), bytes(2)]]);
        expect(decodeTable(encodeTable([]))).toEqual([]);
        expect(decodeTable(bytes(2))).toBeUndefined();
        expect(decodeTable(packed.subarray(0, 32))).toBeUndefined();
        // Not ascending, or a key twice.
        for (const key of [0xff, 0xbb]) {
            const changed = packed.slice();
            changed[20] = key;
            expect(decodeTable(changed)).toBeUndefined();
        }
        expect(() => encodeTable([[bytes(1), bytes(2)], [bytes(1), bytes(3)]])).toThrow(/duplicate table key/);
    });
});

describe("a plugin's tables as rows: one row for each table", () => {
    it("apply, get, range: as the tables in IndexedDB answer", async () => {
        const { records, held } = await world();
        const t = records.tables("alice");
        expect(await t.get("tokens", "Watched", bytes(0x01))).toBeNull();
        expect((await t.range("tokens", "Watched", { first: 10, after: null, last: null, before: null })).edges).toEqual([]);
        expect(await t.apply("tokens", [put("Watched", bytes(0x02), bytes(0xbb)), put("Watched", bytes(0x01), bytes(0xaa)), put("Asked", bytes(0x09), bytes(0xcc))])).toBe(true);
        const one = await t.get("tokens", "Watched", bytes(0x01));
        expect(one).toEqual(bytes(0xaa));
        expect(new Uint8Array(one!.buffer)).toEqual(bytes(0xaa));
        expect(await t.get("tokens", "Asked", bytes(0x09))).toEqual(bytes(0xcc));
        expect((await t.range("tokens", "Watched", { first: 10, after: null, last: null, before: null })).edges).toEqual([
            { node: bytes(0xaa), cursor: bytes(0x01) },
            { node: bytes(0xbb), cursor: bytes(0x02) },
        ]);
        expect((await t.range("tokens", "Watched", { first: 1, after: bytes(0x01), last: null, before: null })).edges).toEqual([{ node: bytes(0xbb), cursor: bytes(0x02) }]);
        // Two tables and the index: three rows. Another user's and another app's tables are other rows.
        expect(held().size).toBe(3);
        expect(await records.tables("bob").get("tokens", "Watched", bytes(0x01))).toBeNull();
        expect(await t.get("profiles", "Watched", bytes(0x01))).toBeNull();
        // A removal; a table emptied is no row.
        expect(await t.apply("tokens", [put("Watched", bytes(0x01), null), put("Watched", bytes(0x02), null)])).toBe(true);
        expect(await t.get("tokens", "Watched", bytes(0x02))).toBeNull();
        expect(held().size).toBe(2);
        expect(await t.apply("tokens", [put("Asked", bytes(0x09), null)])).toBe(true);
        expect(held().size).toBe(0);
    });
    it("uses the original byte slices even if the caller reuses a buffer during a read or write", async () => {
        const { records } = await world();
        const t = records.tables("alice");
        const buffer = bytes(7, 0, 255, 1, 0, 128, 9);
        const key = buffer.subarray(1, 3);
        const write = t.apply("tokens", [put("Watched", key, buffer.subarray(3, 6)), put("Watched", bytes(1), bytes())]);
        buffer.fill(0);
        expect(await write).toBe(true);
        key.set([0, 255]);
        const read = t.get("tokens", "Watched", key);
        const page = t.range("tokens", "Watched", { first: 1, after: key, before: null, last: null });
        key.fill(255);
        expect(await read).toEqual(bytes(1, 0, 128));
        expect((await page).edges).toEqual([{ node: bytes(), cursor: bytes(1) }]);
    });
    it("the plugin's own checks are made on what the store holds NOW; a failed check answers false and writes nothing", async () => {
        const { node, records, held } = await world();
        const t = records.tables("alice");
        await t.apply("tokens", [put("Standing", bytes(0x01), bytes(0xaa))]);
        const before = [...held()].map(([k, value]) => [k, [...value]]);
        node.seen.length = 0;
        expect(await t.apply("tokens", [put("Standing", bytes(0x01), bytes(0xbb), bytes(0xfe))])).toBe(false);
        expect(await t.apply("tokens", [put("Standing", bytes(0x02), bytes(0xbb), bytes(0xaa))])).toBe(false);
        expect(await t.apply("tokens", [put("Watched", bytes(0x01), bytes(0xbb)), put("Standing", bytes(0x01), bytes(0xbb), null)])).toBe(false);
        expect([...held()].map(([k, value]) => [k, [...value]])).toEqual(before);
        expect(node.seen.filter((s) => s.method === "POST")).toEqual([]);
        expect(await t.apply("tokens", [put("Standing", bytes(0x01), bytes(0xbb), bytes(0xaa)), put("Standing", bytes(0x02), bytes(0xcc), null)])).toBe(true);
        expect(await t.get("tokens", "Standing", bytes(0x01))).toEqual(bytes(0xbb));
    });
    it("one read and one batch for an apply over several tables, all or none", async () => {
        const { node, records, held, rows, sealer } = await world();
        const t = records.tables("alice");
        await t.apply("tokens", [put("A", bytes(0x01), bytes(0xaa))]);
        node.seen.length = 0;
        await t.apply("tokens", [put("A", bytes(0x02), bytes(0xbb)), put("B", bytes(0x01), bytes(0xcc)), put("C", bytes(0x01), bytes(0xdd))]);
        expect(node.seen.map((s) => [s.method, s.path.split("?")[0], s.status])).toEqual([
            ["GET", "/kv/read", 200],
            ["POST", "/kv/batch", 204],
        ]);
        // The batch refused by the node: none of the tables changed, and it is said as not stored.
        const before = [...held()].map(([k, value]) => [k, [...value]]);
        const refused = hostRecords({ kind: "node", read: (keys) => rows.read(keys), batch: (ops) => (node.fail(500), rows.batch(ops)) }, sealer);
        expect(await rejects(refused.tables("alice").apply("tokens", [put("A", bytes(0x03), bytes(0xee)), put("D", bytes(0x01), bytes(0xff))]))).toMatch(/^not-stored: /);
        expect([...held()].map(([k, value]) => [k, [...value]])).toEqual(before);
    });
    it(`a table over ${MOST_PLAIN_BYTES} bytes: apply REFUSES before anything is sent, and the table is as it was`, async () => {
        const { node, records } = await world();
        const t = records.tables("alice");
        const overhead = encodeTable([[bytes(1), bytes()]]).length;
        const fits = new Uint8Array(MOST_PLAIN_BYTES - overhead).fill(0xab);
        expect(await t.apply("tokens", [put("Big", bytes(0x01), fits)])).toBe(true);
        node.seen.length = 0;
        expect(await rejects(t.apply("tokens", [put("Big", bytes(0x01), new Uint8Array(fits.length + 1))]))).toBe(`too-large: the table Big would be over ${MOST_PLAIN_BYTES} bytes on this device; nothing was stored`);
        expect(await rejects(t.apply("tokens", [put("Small", bytes(0x01), bytes(0xaa)), put("Big", bytes(0x02), bytes())]))).toMatch(/^too-large: /);
        expect(node.seen.filter((s) => s.method === "POST")).toEqual([]);
        expect(await t.get("tokens", "Big", bytes(0x01))).toEqual(fits);
        expect(await t.get("tokens", "Small", bytes(0x01))).toBeNull();
    });
    it("a table that cannot be read FAILS the call: it is never empty for a read, and is not overwritten", async () => {
        const { node, records, held, sealer, device } = await world();
        const t = records.tables("alice");
        await t.apply("tokens", [put("Standing", bytes(0x01), bytes(0xaa))]);
        const name = await sealer.nameOf("non-trx:host:host-table:alice:tokens:Standing");
        const good = held().get(name)!;
        const page = { first: 10, after: null, last: null, before: null };
        const allFail = async (how: string) => {
            expect(await rejects(t.get("tokens", "Standing", bytes(0x01))), how).toMatch(/^unavailable: /);
            expect(await rejects(t.range("tokens", "Standing", page)), how).toMatch(/^unavailable: /);
            expect(await rejects(t.apply("tokens", [put("Standing", bytes(0x02), bytes(0xbb))])), how).toMatch(/^unavailable: /);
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
        const extended = list(record("ExtendedEntry", { key: byteString, value: byteString, extra: optional(byteString) }));
        node.put(device, name, await sealer.seal(name, extended.encodeChecked([
            { key: bytes(1), value: bytes(0xaa), extra: null },
            { key: bytes(2), value: bytes(0xbb), extra: bytes(3) },
        ])));
        await allFail("unknown field after the requested key");
        node.put(device, name, good);
        expect(await t.get("tokens", "Standing", bytes(0x01))).toEqual(bytes(0xaa));
    });
    it(`at most ${MOST_TABLES_PER_APP} tables of one app for one user: a ninth is refused`, async () => {
        const { records } = await world();
        const t = records.tables("alice");
        for (let i = 0; i < MOST_TABLES_PER_APP; ++i) await t.apply("tokens", [put(`T${i}`, bytes(0x01), bytes(0xaa))]);
        expect(await rejects(t.apply("tokens", [put("T8", bytes(0x01), bytes(0xaa))]))).toMatch(/^refused: more than 8 tables/);
        expect(await t.get("tokens", "T8", bytes(0x01))).toBeNull();
        // Another app, another user: their own eight. One emptied makes room.
        expect(await t.apply("profiles", [put("T8", bytes(0x01), bytes(0xaa))])).toBe(true);
        expect(await records.tables("bob").apply("tokens", [put("T8", bytes(0x01), bytes(0xaa))])).toBe(true);
        expect(await t.apply("tokens", [put("T0", bytes(0x01), null), put("T8", bytes(0x01), bytes(0xaa))])).toBe(true);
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
        const store = racing(rows, () => other.apply("tokens", [put("Standing", bytes(++n), bytes(0x0f))]), 1);
        const mine = hostRecords(store, sealer).tables("alice");
        expect(await mine.apply("tokens", [put("Standing", bytes(0xaa), bytes(0x01))])).toBe(true);
        expect(store.batches).toBe(2);
        expect((await mine.range("tokens", "Standing", { first: 10, after: null, last: null, before: null })).edges.map((e) => e.cursor)).toEqual([bytes(0x01), bytes(0xaa)]);
    });
    it("the plugin's check is evaluated again on the fresh copy: it passed on the old one, fails on the new one, apply answers false", async () => {
        const { rows, sealer, records } = await world();
        const other = records.tables("alice");
        await other.apply("tokens", [put("Standing", bytes(0x01), bytes(0x05))]);
        // "spent so far" is 05 when read; another host makes it 09 before this one writes 07.
        const store = racing(rows, () => other.apply("tokens", [put("Standing", bytes(0x01), bytes(0x09), bytes(0x05))]), 1);
        const mine = hostRecords(store, sealer).tables("alice");
        expect(await mine.apply("tokens", [put("Standing", bytes(0x01), bytes(0x07), bytes(0x05))])).toBe(false);
        expect(await other.get("tokens", "Standing", bytes(0x01))).toEqual(bytes(0x09));
    });
    it(`still written elsewhere after ${CAS_ROUNDS} rounds: the call fails as busy, having stored nothing of its own`, async () => {
        const { rows, sealer, records } = await world();
        const other = records.tables("alice");
        let n = 0;
        // (Each time a row of the table AND a table never written before: the index changes too.)
        const store = racing(rows, () => other.apply("tokens", [put("Standing", bytes(++n), bytes(0x0f)), put(`New${n}`, bytes(0x01), bytes(0x0f))]), 99);
        const mine = hostRecords(store, sealer);
        expect(await rejects(mine.tables("alice").apply("tokens", [put("Standing", bytes(0xaa), bytes(0x01))]))).toMatch(/^busy: /);
        expect(store.batches).toBe(CAS_ROUNDS);
        expect(await other.get("tokens", "Standing", bytes(0xaa))).toBeNull();
    });
    it("two hosts apply at once to one table with the same check: exactly one wins the first round, and only one in the end", async () => {
        const { rows, sealer } = await world();
        const a = hostRecords(rows, sealer).tables("alice");
        const b = hostRecords(rows, sealer).tables("alice");
        await a.apply("tokens", [put("Standing", bytes(0x01), bytes(0x00))]);
        const results = await Promise.all([a.apply("tokens", [put("Standing", bytes(0x01), bytes(0x0a), bytes(0x00))]), b.apply("tokens", [put("Standing", bytes(0x01), bytes(0x0b), bytes(0x00))])]);
        expect(results.filter(Boolean).length).toBe(1);
        expect(await a.get("tokens", "Standing", bytes(0x01))).toEqual(results[0] ? bytes(0x0a) : bytes(0x0b));
    });
    it("two hosts write DIFFERENT new tables at once: both are stored and both are in the index (the index row is swapped too)", async () => {
        const { rows, sealer, records, held } = await world();
        const a = hostRecords(rows, sealer).tables("alice");
        const b = hostRecords(rows, sealer).tables("alice");
        expect(await Promise.all([a.apply("tokens", [put("A", bytes(0x01), bytes(0xaa))]), b.apply("profiles", [put("B", bytes(0x01), bytes(0xbb))])])).toEqual([true, true]);
        expect(held().size).toBe(3);
        expect(await records.clear()).toEqual({ ok: true, removed: 2 });
        expect(held().size).toBe(0);
    });
    it("a row read and not written is still checked: a write decided on table A's content does not pass if A changed", async () => {
        const { rows, sealer, records } = await world();
        const other = records.tables("alice");
        await other.apply("tokens", [put("A", bytes(0x01), bytes(0xaa))]);
        const store = racing(rows, () => other.apply("tokens", [put("A", bytes(0x01), bytes(0xff))]), 1);
        const mine = hostRecords(store, sealer).tables("alice");
        // "write B only if A[01] is aa": A changes meanwhile; decided again, the check fails.
        expect(await mine.apply("tokens", [{ table: "A", key: bytes(0x01), value: bytes(0xaa), check: true, expect: bytes(0xaa) }, put("B", bytes(0x01), bytes(0xbb))])).toBe(false);
        expect(await other.get("tokens", "B", bytes(0x01))).toBeNull();
    });
});

describe("the index, and signing out of the browser", () => {
    it("no row without its name in the index, written in the SAME batch as the row's first write", async () => {
        const { node, records, held, sealer } = await world();
        await records.tables("alice").apply("tokens", [put("Standing", bytes(0x01), bytes(0xaa))]);
        const batches = node.seen.filter((s) => s.method === "POST");
        expect(batches.length).toBe(1);
        const index = held().get(await sealer.nameOf("non-trx:host:host-index"))!;
        const plain = (await sealer.open(await sealer.nameOf("non-trx:host:host-index"), index))!;
        expect(list(utf8).decode(plain)).toEqual(["host-table:alice:tokens:Standing"]);
        // A later write of the same table does not touch the index.
        await records.tables("alice").apply("tokens", [put("A", bytes(0x01), bytes(0xaa))]);
        const again = held().get(await sealer.nameOf("non-trx:host:host-index"))!;
        await records.tables("alice").apply("tokens", [put("A", bytes(0x02), bytes(0xbb))]);
        expect([...held().get(await sealer.nameOf("non-trx:host:host-index"))!]).toEqual([...again]);
    });
    it("an index that does not open is not an empty index: nothing is written past it, and clear says the rows remain", async () => {
        const { node, records, held, sealer, device } = await world();
        await records.tables("alice").apply("tokens", [put("Standing", bytes(0x01), bytes(0xaa))]);
        const name = await sealer.nameOf("non-trx:host:host-index");
        node.put(device, name, held().get(name)!.map((b, i) => (i === 13 ? b ^ 1 : b)));
        expect(await rejects(records.tables("alice").apply("tokens", [put("A", bytes(0x01), bytes(0xaa))]))).toMatch(/^unavailable: .*list of the host's records does not read/);
        expect(await records.clear()).toEqual({ ok: false, why: "the device's list of the host's records does not read" });
        expect(held().size).toBe(2);
        // The table itself still reads (it is found by its own name, not by the index).
        expect(await records.tables("alice").get("tokens", "Standing", bytes(0x01))).toEqual(bytes(0xaa));
    });
    it("clear removes every row the index names and the index: the tables of every user and app; the legacy path's rows stay", async () => {
        const { node, records, held, device } = await world();
        const legacy = "c".repeat(64);
        node.put(device, legacy, new Uint8Array(40));
        await records.tables("alice").apply("tokens", [put("Standing", bytes(0x01), bytes(0xaa)), put("Watched", bytes(0x01), bytes(0xbb))]);
        await records.tables("bob").apply("profiles", [put("Permission", bytes(0x01), bytes(0xaa))]);
        expect(held().size).toBe(1 + 3 + 1);
        expect(await records.clear()).toEqual({ ok: true, removed: 3 });
        expect([...held().keys()]).toEqual([legacy]);
        expect(await records.tables("alice").get("tokens", "Standing", bytes(0x01))).toBeNull();
        expect(await records.clear()).toEqual({ ok: true, removed: 0 });
    });
    it("clear with more rows than one batch takes: all go, the index last", async () => {
        const { node, records, held } = await world();
        for (let i = 0; i < 9; ++i) for (let j = 0; j < 8; ++j) await records.tables(`user${i}`).apply("tokens", [put(`T${j}`, bytes(0x01), bytes(0xaa))]);
        expect(held().size).toBe(73);
        node.seen.length = 0;
        expect(await records.clear()).toEqual({ ok: true, removed: 72 });
        expect(node.seen.filter((s) => s.method === "POST").length).toBe(2);
        expect(held().size).toBe(0);
    }, 30_000);
    it("a host writes a row while the browser is being signed out: the index it added to is read again and that row goes too", async () => {
        const { rows, sealer, records, held } = await world();
        await records.tables("alice").apply("tokens", [put("Standing", bytes(0x01), bytes(0xaa))]);
        let raced = false;
        const store: RowStore = {
            kind: "node",
            read: (keys) => rows.read(keys),
            batch: async (ops) => {
                if (!raced) {
                    raced = true;
                    await records.tables("alice").apply("tokens", [put("Late", bytes(0x01), bytes(0xaa))]);
                }
                return rows.batch(ops);
            },
        };
        expect(await hostRecords(store, sealer).clear()).toEqual({ ok: true, removed: 2 });
        expect(held().size).toBe(0);
    });
    it("a node that fails: clear never throws and says the rows remain; `clearEverywhere` still clears this browser and says so", async () => {
        const { node, records, held, rows, sealer } = await world();
        await records.tables("alice").apply("tokens", [put("Standing", bytes(0x01), bytes(0xaa))]);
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
    it("tables work through it as they do directly, and only sealed rows and names cross", async () => {
        const { rows, sealer, held } = await world();
        const { server, asker, crossed } = ports();
        serveRows(server, rows);
        const records = hostRecords(remoteRows(asker), sealer);
        expect(await records.tables("alice").apply("tokens", [put("Standing", bytes(0x01), bytes(0xaa))])).toBe(true);
        expect(await records.tables("alice").get("tokens", "Standing", bytes(0x01))).toEqual(bytes(0xaa));
        expect(held().size).toBe(2);
        const text = Buffer.from(JSON.stringify(crossed, (_, v) => (v instanceof Uint8Array ? Buffer.from(v).toString("latin1") : v))).toString("latin1");
        expect(text).not.toMatch(/alice|tokens|Standing|host-table|host-index/);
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
        expect(await rejects(hostRecords(thrown, sealer).tables("alice").get("tokens", "Standing", bytes(0x01)))).toMatch(/^unavailable: /);
    });
    it("the frame goes: what was asked is answered as NOT answered (never absent, never a conflict), and so is what is asked after", async () => {
        const { rows, sealer } = await world();
        const { server, asker, cut } = ports();
        serveRows(server, rows);
        const remote = remoteRows(asker);
        const records = hostRecords(remote, sealer);
        await records.tables("alice").apply("tokens", [put("Standing", bytes(0x01), bytes(0xaa))]);
        cut();
        const pending = [remote.read(["a".repeat(64)]), remote.batch([{ key: "a".repeat(64), value: null }])] as const;
        const kept = rejects(records.tables("alice").get("tokens", "Standing", bytes(0x01)));
        remote.gone();
        expect(await pending[0]).toMatchObject({ ok: false });
        expect(await pending[1]).toMatchObject({ ok: false, conflict: false });
        // (Never "no row": a plugin does not take what it could not read for no permission, nor for one.)
        expect(await kept).toMatch(/^unavailable: /);
        expect(await rejects(records.tables("alice").get("tokens", "Standing", bytes(0x01)))).toMatch(/^unavailable: /);
        expect(await rejects(records.tables("alice").apply("tokens", [put("A", bytes(0x01), bytes(0xaa))]))).toMatch(/^unavailable: /);
    });
});
