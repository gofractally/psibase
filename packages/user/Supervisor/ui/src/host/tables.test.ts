// The table layer keeps page.rs's and store.rs's rules: these are the cases
// of rust/psibase_client_plugin/src/page.rs's own tests, and the writes'.
//
// And the two buckets (`local`: this device; `shared`: all devices of this
// user): every call names its table's bucket and is held to it; the rows
// are where they were before tables said one; and a store that kept a write
// tells the other stores of the same chain, user and app which table and
// which keys changed.
import { afterEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import { BUILT_BEFORE_BUCKETS, MAX_CHANGED_KEYS, type Locker, type TableChannel, channelName, createTableStore, indexedDbBackend, memoryBackend, pageOf } from "./tables";
import before from "./tables-before-buckets.fixture.json";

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
    /** What a group of writes says of its tables' buckets. */
    const buckets = (...named: [string, string][]) => named.map(([table, bucket]) => ({ table, bucket }));
    const TU = buckets(["T", "local"], ["U", "local"]);
    it("applies a group of writes whole, or not at all", async () => {
        const store = createTableStore("alice", memoryBackend());
        expect(await store.apply("app", [write("T", "01", "aa"), write("U", "02", "bb")], TU)).toBe(true);
        // The second write's check fails: the first is not applied either.
        expect(await store.apply("app", [write("T", "01", "cc"), write("U", "02", "dd", "zz")], TU)).toBe(false);
        expect(await store.get("app", "T", "01", "local")).toBe("aa");
        // A check for "no row" and a removal.
        expect(await store.apply("app", [write("T", "09", "ee", null), write("U", "02", null, "bb")], TU)).toBe(true);
        expect(await store.get("app", "U", "02", "local")).toBe(null);
        expect(nodes(await store.range("app", "T", first(10), "local"))).toEqual(["aa", "ee"]);
    });
    it("keeps one app's tables from another's, and a bound table where its adapter says", async () => {
        const store = createTableStore("alice", memoryBackend());
        await store.apply("one", [write("T", "01", "aa")], buckets(["T", "local"]));
        expect(await store.get("two", "T", "01", "local")).toBe(null);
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
        expect(await store.get("one", "Bound", "07", "local")).toBe("legacy");
        await store.apply("one", [write("Bound", "08", "new", null)], buckets(["Bound", "local"]));
        expect([...elsewhere.keys()]).toEqual(["07", "08"]);
    });

    // ------------------------------------------------------- the two buckets

    it("keeps a table of each bucket, and tells its backend the bucket of every table it touches", async () => {
        const kept = memoryBackend();
        const asked: [string, string, string][] = [];
        const store = createTableStore("alice", (app, table, bucket) => (asked.push([app, table, bucket]), kept(app, table, bucket)));
        expect(await store.apply("app", [write("Mark", "01", "aa")], buckets(["Mark", "local"]))).toBe(true);
        expect(await store.apply("app", [write("Choice", "02", "bb")], buckets(["Choice", "shared"]))).toBe(true);
        expect(await store.get("app", "Mark", "01", "local")).toBe("aa");
        expect(await store.get("app", "Choice", "02", "shared")).toBe("bb");
        expect(nodes(await store.range("app", "Mark", first(5), "local"))).toEqual(["aa"]);
        expect(nodes(await store.range("app", "Choice", first(5), "shared"))).toEqual(["bb"]);
        expect(new Set(asked.map((call) => call.join(" ")))).toEqual(new Set(["app Mark local", "app Choice shared"]));
        expect(asked.length).toBe(6);
    });

    it("refuses a call that names no bucket in words that say what to do, and one whose word is no bucket's; nothing of it is kept or remembered", async () => {
        const store = createTableStore("alice", memoryBackend());
        const said = "host: the table T was named with no bucket: this plugin was built before tables said local or shared: build it again";
        expect(BUILT_BEFORE_BUCKETS).toBe("this plugin was built before tables said local or shared: build it again");
        // (As a plugin built before the buckets sends them: the member is not there, which the broker says as null.)
        for (const none of [undefined, null]) {
            await expect(store.get("app", "T", "01", none)).rejects.toThrow(said);
            await expect(store.range("app", "T", first(5), none)).rejects.toThrow(said);
            await expect(store.apply("app", [write("T", "01", "aa")], none)).rejects.toThrow(said);
        }
        // A group that names a bucket for one of its tables and none for another: all of it is refused.
        await expect(store.apply("app", [write("U", "02", "bb"), write("T", "01", "aa")], buckets(["U", "local"]))).rejects.toThrow(said);
        for (const word of ["", "Local", "persistent", "transient", 1, true, {}, ["local"]]) {
            await expect(store.get("app", "T", "01", word)).rejects.toThrow("a bucket is local or shared");
            await expect(store.apply("app", [write("T", "01", "aa")], [{ table: "T", bucket: word }])).rejects.toThrow("a bucket is local or shared");
        }
        for (const list of ["local", 7, { T: "local" }, [null], ["T"], [{ bucket: "local" }]])
            await expect(store.apply("app", [write("T", "01", "aa")], list)).rejects.toThrow("host: the buckets of a group of writes are a list of tables and their buckets");
        // Nothing was written, and no refused call made either table one bucket's: each is named now, in the other bucket than the refused group said.
        expect(await store.get("app", "T", "01", "shared")).toBe(null);
        expect(await store.get("app", "U", "02", "shared")).toBe(null);
    });

    it("a table has one bucket: a call that names another than before is refused, for reads and writes, and each app's tables are its own", async () => {
        const store = createTableStore("alice", memoryBackend());
        await store.apply("app", [write("T", "01", "aa")], buckets(["T", "local"]));
        const said = "host: the table T is kept in the local bucket and was named as shared: a table has one bucket";
        await expect(store.get("app", "T", "01", "shared")).rejects.toThrow(said);
        await expect(store.range("app", "T", first(5), "shared")).rejects.toThrow(said);
        await expect(store.apply("app", [write("T", "02", "bb")], buckets(["T", "shared"]))).rejects.toThrow(said);
        // In a group with another table: the whole group is refused, and the other table is not made anything.
        await expect(store.apply("app", [write("U", "05", "ee"), write("T", "02", "bb")], buckets(["U", "local"], ["T", "shared"]))).rejects.toThrow(said);
        expect(await store.get("app", "U", "05", "shared")).toBe(null);
        // One table in two buckets in one group, the first time it is named at all.
        await expect(store.apply("app", [write("V", "01", "aa")], buckets(["V", "local"], ["V", "shared"]))).rejects.toThrow("host: the table V was named in two buckets: a table has one bucket");
        expect(await store.get("app", "V", "01", "shared")).toBe(null);
        // The table is where it was, and is served as before.
        expect(await store.get("app", "T", "01", "local")).toBe("aa");
        expect(nodes(await store.range("app", "T", first(5), "local"))).toEqual(["aa"]);
        // Another app's table of the same name is another table.
        expect(await store.get("other", "T", "01", "shared")).toBe(null);
    });

    it("a group of both buckets is one write under one lock, all of it or none", async () => {
        const locks: string[] = [];
        const counted: Locker = (name, run) => (locks.push(name), run());
        const puts: string[] = [];
        const kept = memoryBackend();
        const store = createTableStore(
            "alice",
            (app, table, bucket) => {
                const backend = kept(app, table, bucket);
                return { ...backend, put: (rows) => (puts.push(`${table} ${bucket}`), backend.put(rows)) };
            },
            counted,
        );
        const both = buckets(["Mark", "local"], ["Choice", "shared"]);
        expect(await store.apply("app", [write("Mark", "01", "aa"), write("Choice", "02", "bb")], both)).toBe(true);
        expect(locks).toEqual(["psibase-client-plugin-tables:alice:app"]);
        expect(puts).toEqual(["Mark local", "Choice shared"]);
        // A condition on the shared table's row fails: the local table's row of the same group is not written, nor anything else.
        expect(await store.apply("app", [write("Mark", "01", "cc"), write("Mark", "03", "dd"), write("Choice", "02", "ee", null)], both)).toBe(false);
        expect(locks.length).toBe(2);
        expect(puts.length).toBe(2);
        expect(await store.get("app", "Mark", "01", "local")).toBe("aa");
        expect(await store.get("app", "Mark", "03", "local")).toBe(null);
        expect(await store.get("app", "Choice", "02", "shared")).toBe("bb");
        // And the other way round: a condition on the local row keeps the shared row from being written.
        expect(await store.apply("app", [write("Choice", "02", "ff"), write("Mark", "01", "gg", "zz")], both)).toBe(false);
        expect(await store.get("app", "Choice", "02", "shared")).toBe("bb");
    });
});

// THE ROWS KEPT BEFORE TABLES SAID A BUCKET. `tables-before-buckets.fixture.json` is what the store wrote into
// IndexedDB BEFORE this change (written down by running that code against ./idb-fake.ts, with the rows a plugin of
// that time packed: the runtime's own fixture, rust/psibase_client_plugin/tests/data): alice's tables `Counter`
// and `Choice` of the app `test`, and rows that are another app's, another user's and another chain's under the
// same table name and key. The store of now reads them where they are, for a table that says `local` and for one
// that says `shared`, and writes on in the same place.
describe("the rows IndexedDB held before tables said local or shared", () => {
    afterEach(() => vi.unstubAllGlobals());
    const write = (table: string, key: string, value: string | null) => ({ table, key, value, check: false, expect: null });
    /** A fake IndexedDB that holds the fixture's records, put there as they are. */
    const held = async () => {
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        const fake = fakeIndexedDb();
        const db = await new Promise<IDBDatabase>((resolve) => {
            const request = fake.idb.open(before.database, 1);
            request.onupgradeneeded = () => request.result.createObjectStore(before.store);
            request.onsuccess = () => resolve(request.result);
        });
        const tx = db.transaction(before.store, "readwrite");
        for (const [key, value] of before.records as [string[], string][]) tx.objectStore(before.store).put(value, key);
        await new Promise<void>((resolve) => (tx.oncomplete = () => resolve()));
        const read = (key: string[]) =>
            new Promise<unknown>((resolve) => {
                const request = db.transaction(before.store, "readonly").objectStore(before.store).get(key);
                request.onsuccess = () => resolve(request.result);
            });
        return { fake, read };
    };

    it("are read for a table of each word, and no other app's, user's or chain's row with them", async () => {
        const { fake } = await held();
        const store = createTableStore("alice", indexedDbBackend("c0ffee", "alice", fake.idb));
        // `Counter`, which now says `local`.
        expect(await store.get("test", "Counter", "00000007", "local")).toBe("0C070000000400000000000000");
        expect(nodes(await store.range("test", "Counter", first(10), "local"))).toEqual(["0C070000000400000000000000", "0C2C0100000900000000000000"]);
        // `Choice`, which now says `shared`.
        expect(await store.get("test", "Choice", "6461726B0000", "shared")).toBe("0500000005000000016461726B");
        expect(nodes(await store.range("test", "Choice", first(10), "shared"))).toEqual(["0500000005000000016461726B", "050000000500000000736F756E64"]);
        // The same table name and key of another app, as kept.
        expect(await store.get("other", "Counter", "00000007", "local")).toBe("0C07000000FF00000000000000");
        // Another user's and another chain's are theirs.
        const bob = createTableStore("bob", indexedDbBackend("c0ffee", "bob", fake.idb));
        expect(nodes(await bob.range("test", "Counter", first(10), "shared"))).toEqual(["0C07000000EE00000000000000"]);
        const elsewhere = createTableStore("alice", indexedDbBackend("decade", "alice", fake.idb));
        expect(nodes(await elsewhere.range("test", "Counter", first(10), "local"))).toEqual(["0C07000000DD00000000000000"]);
    });

    it("are written on where they are: the same database, object store and key for both words, and nothing beside them", async () => {
        const { fake, read } = await held();
        const keysBefore = fake.keys(before.database, before.store);
        const store = createTableStore("alice", indexedDbBackend("c0ffee", "alice", fake.idb));
        // A row of each table is replaced, in one group of both buckets.
        expect(
            await store.apply("test", [write("Counter", "00000007", "0C070000000500000000000000"), write("Choice", "6461726B0000", "0500000005000000006461726B")], [
                { table: "Counter", bucket: "local" },
                { table: "Choice", bucket: "shared" },
            ]),
        ).toBe(true);
        expect(fake.keys(before.database, before.store)).toEqual(keysBefore);
        expect(await read(["c0ffee", "alice", "test", "Counter", "00000007"])).toBe("0C070000000500000000000000");
        expect(await read(["c0ffee", "alice", "test", "Choice", "6461726B0000"])).toBe("0500000005000000006461726B");
        // A new row of the shared table is one more key of the same form.
        await store.apply("test", [write("Choice", "6E6577", "AA")], [{ table: "Choice", bucket: "shared" }]);
        expect(fake.keys(before.database, before.store)).toEqual([...keysBefore!, ["c0ffee", "alice", "test", "Choice", "6E6577"]].sort());
        // And a removed one is gone from there.
        await store.apply("test", [write("Counter", "0000012C", null)], [{ table: "Counter", bucket: "local" }]);
        expect(await read(["c0ffee", "alice", "test", "Counter", "0000012C"])).toBe(undefined);
    });
});

// A ROW CHANGED UNDER A PLUGIN: two stores (two hosts: two tabs where each page has its own) over the same rows and
// one channel. The channel here is a stand-in for this origin's BroadcastChannel: every listener of a name hears
// what is posted under that name, THE POSTER'S OWN TOO (the browser's does not hand a channel object its own
// message; a store does not count on that).
describe("a store that kept a write tells the other stores of the same chain, user and app", () => {
    const write = (table: string, key: string, value: string | null, expect?: string | null) => ({ table, key, value, check: expect !== undefined, expect: expect ?? null });
    const hub = () => {
        const listeners = new Map<string, ((message: unknown) => void)[]>();
        const posted: { name: string; message: unknown }[] = [];
        const say = (name: string, message: unknown) => {
            for (const heard of listeners.get(name) ?? []) heard(structuredClone(message));
        };
        const channel = (name: string): TableChannel => ({
            post: (message) => (posted.push({ name, message }), say(name, message)),
            listen: (heard) => void (listeners.get(name) ?? listeners.set(name, []).get(name)!).push(heard),
        });
        return { channel, posted, say };
    };
    /** A store of `user` on `chain` over `kept`, and what its host was told changed, an app at a time. */
    const host = (kept: ReturnType<typeof memoryBackend>, channel: (name: string) => TableChannel, user = "alice", chain = "c0ffee") => {
        const store = createTableStore(user, kept, undefined, { chain, channel });
        const told: string[] = [];
        const watch = (app: string) => store.watch(app, (table, keys) => void told.push(`${app} ${table} ${keys.join(",")}`));
        return { store, told, watch };
    };
    const CONTACT = [{ table: "Contact", bucket: "shared" }];

    it("which table and which keys, never a row; the store that wrote is not told; the other reads the row by its own call", async () => {
        const kept = memoryBackend();
        const air = hub();
        const one = host(kept, air.channel);
        const two = host(kept, air.channel);
        one.watch("contacts");
        two.watch("contacts");
        // Each host's plugin has read the table (it holds something of it).
        await one.store.range("contacts", "Contact", first(10), "shared");
        await two.store.range("contacts", "Contact", first(10), "shared");
        expect(await one.store.apply("contacts", [write("Contact", "B0B0", "C0FFEE11"), write("Contact", "CA01", "C0FFEE22")], CONTACT)).toBe(true);
        expect(two.told).toEqual(["contacts Contact B0B0,CA01"]);
        expect(one.told).toEqual([]);
        // What travelled: who, which app, which table and keys. No row, and nothing else.
        expect(air.posted.length).toBe(1);
        expect(air.posted[0].name).toBe(channelName("c0ffee", "alice", "contacts"));
        const message = air.posted[0].message as Record<string, unknown>;
        expect(Object.keys(message).sort()).toEqual(["app", "changed", "from"]);
        expect([message.app, message.changed]).toEqual(["contacts", [["Contact", ["B0B0", "CA01"]]]]);
        expect(JSON.stringify(message)).not.toContain("C0FFEE");
        // The one that was told reads the rows from the store, as it reads any.
        expect(await two.store.get("contacts", "Contact", "B0B0", "shared")).toBe("C0FFEE11");
        // A removal is told too, by its key; and the table of the other bucket, the same way.
        await two.store.range("contacts", "Asked", first(10), "local");
        await one.store.apply("contacts", [write("Contact", "B0B0", null), write("Asked", "07", "AA")], [...CONTACT, { table: "Asked", bucket: "local" }]);
        expect(two.told.slice(1)).toEqual(["contacts Contact B0B0", "contacts Asked 07"]);
        // It goes both ways.
        await two.store.apply("contacts", [write("Contact", "DA7E", "C0FFEE33")], CONTACT);
        expect(one.told).toEqual(["contacts Contact DA7E"]);
        expect(two.told.length).toBe(3);
    });

    it("a group that was not applied tells nobody, and a store that stopped watching is told nothing", async () => {
        const kept = memoryBackend();
        const air = hub();
        const one = host(kept, air.channel);
        const two = host(kept, air.channel);
        const stop = two.watch("contacts");
        await two.store.range("contacts", "Contact", first(10), "shared");
        // Its condition fails: nothing is written, so nothing changed under anybody.
        expect(await one.store.apply("contacts", [write("Contact", "B0B0", "11", "22")], CONTACT)).toBe(false);
        expect(air.posted).toEqual([]);
        expect(two.told).toEqual([]);
        // A refused group (no bucket) neither.
        await expect(one.store.apply("contacts", [write("Contact", "B0B0", "11")], undefined)).rejects.toThrow(BUILT_BEFORE_BUCKETS);
        expect(air.posted).toEqual([]);
        stop();
        expect(await one.store.apply("contacts", [write("Contact", "B0B0", "11")], CONTACT)).toBe(true);
        expect(two.told).toEqual([]);
    });

    it("more keys of one table than a store lists are said as none: any row may have changed", async () => {
        const kept = memoryBackend();
        const air = hub();
        const one = host(kept, air.channel);
        const two = host(kept, air.channel);
        two.watch("contacts");
        await two.store.range("contacts", "Contact", first(10), "shared");
        const key = (n: number) => n.toString(16).padStart(4, "0").toUpperCase();
        await one.store.apply("contacts", Array.from({ length: MAX_CHANGED_KEYS }, (_, n) => write("Contact", key(n), "AA")), CONTACT);
        expect(two.told).toEqual([`contacts Contact ${Array.from({ length: MAX_CHANGED_KEYS }, (_, n) => key(n)).join(",")}`]);
        await one.store.apply("contacts", Array.from({ length: MAX_CHANGED_KEYS + 1 }, (_, n) => write("Contact", key(n), "BB")), CONTACT);
        expect(two.told[1]).toBe("contacts Contact ");
        // (A key written twice in one group is one key.)
        await one.store.apply("contacts", [write("Contact", "0001", "CC"), write("Contact", "0001", "DD")], CONTACT);
        expect(two.told[2]).toBe("contacts Contact 0001");
    });

    it("never another app's tables, another user's or another chain's", async () => {
        const kept = memoryBackend();
        const air = hub();
        const writer = host(kept, air.channel);
        const sameAppOtherUser = host(kept, air.channel, "bob");
        const sameAppOtherChain = host(kept, air.channel, "alice", "decade");
        const otherApp = host(kept, air.channel);
        const same = host(kept, air.channel);
        for (const other of [sameAppOtherUser, sameAppOtherChain, same]) {
            other.watch("contacts");
            await other.store.range("contacts", "Contact", first(10), "shared");
        }
        // (The other app has a table of the same name, and has read it.)
        otherApp.watch("chat");
        await otherApp.store.range("chat", "Contact", first(10), "shared");
        await writer.store.apply("contacts", [write("Contact", "B0B0", "11")], CONTACT);
        expect(same.told).toEqual(["contacts Contact B0B0"]);
        expect([sameAppOtherUser.told, sameAppOtherChain.told, otherApp.told]).toEqual([[], [], []]);
    });

    it("the channel's name holds the chain, the user and the app, each whole", () => {
        expect(channelName("c0ffee", "alice", "contacts")).toBe('psibase-client-plugin-tables:["c0ffee","alice","contacts"]');
        const names = [
            channelName("c0ffee", "alice", "contacts"),
            channelName("decade", "alice", "contacts"),
            channelName("c0ffee", "bob", "contacts"),
            channelName("c0ffee", "alice", "chat"),
            // (No two of the three run together into another three.)
            channelName("c0ffee", 'alice","contacts', ""),
            channelName("c0ffee", "", 'alice","contacts'),
            channelName('c0ffee","alice', "contacts", ""),
        ];
        expect(new Set(names).size).toBe(names.length);
    });

    it("a forged or foreign message changes nothing and breaks nothing: wrong shape, another app's name, a table the plugin has not named", async () => {
        const kept = memoryBackend();
        const air = hub();
        const one = host(kept, air.channel);
        const two = host(kept, air.channel);
        two.watch("contacts");
        two.watch("chat");
        await two.store.range("contacts", "Contact", first(10), "shared");
        await two.store.range("chat", "Room", first(10), "local");
        const name = channelName("c0ffee", "alice", "contacts");
        const good = { from: "somebody", app: "contacts", changed: [["Contact", ["B0B0"]]] };
        const forged: unknown[] = [
            // Not a store's word at all.
            undefined,
            null,
            0,
            "Contact",
            [],
            [good],
            {},
            // A member missing or of another kind.
            { app: "contacts", changed: good.changed },
            { from: "somebody", changed: good.changed },
            { from: "somebody", app: "contacts" },
            { ...good, from: 7 },
            { ...good, app: ["contacts"] },
            { ...good, changed: "Contact" },
            { ...good, changed: { Contact: ["B0B0"] } },
            { ...good, changed: [["Contact"]] },
            { ...good, changed: [["Contact", "B0B0"]] },
            { ...good, changed: [[7, ["B0B0"]]] },
            { ...good, changed: [["Contact", ["B0B0"], "C0FFEE11"]] },
            // One entry that is not one spoils the message.
            { ...good, changed: [["Contact", ["B0B0"]], null] },
            // Keys that are no keys: not text, not hex, half a byte, more than a store lists.
            { ...good, changed: [["Contact", [7]]] },
            { ...good, changed: [["Contact", ["B0B0", "not hex"]]] },
            { ...good, changed: [["Contact", ["B0B"]]] },
            { ...good, changed: [["Contact", Array.from({ length: MAX_CHANGED_KEYS + 1 }, () => "00")]] },
            // ANOTHER APP'S NAME in the body, on this app's channel: for an app this host runs, and a table it has named.
            { from: "somebody", app: "chat", changed: [["Room", ["01"]]] },
            { from: "somebody", app: "chat", changed: [["Contact", ["B0B0"]]] },
            // A TABLE THE PLUGIN HAS NOT NAMED in this host (another app's table name among them).
            { ...good, changed: [["Never", ["01"]]] },
            { ...good, changed: [["Room", ["01"]]] },
        ];
        for (const message of forged) expect(() => air.say(name, message)).not.toThrow();
        expect(two.told).toEqual([]);
        // A message with one table the plugin has named and one it has not: the one it has is passed on.
        air.say(name, { ...good, changed: [["Never", ["01"]], ["Contact", ["B0B0", "ca01"]]] });
        expect(two.told).toEqual(["contacts Contact B0B0,ca01"]);
        // And after all of that a store's own word is heard as ever.
        await one.store.apply("contacts", [write("Contact", "DA7E", "11")], CONTACT);
        expect(two.told).toEqual(["contacts Contact B0B0,ca01", "contacts Contact DA7E"]);
    });

    it("a store that was given no chain opens no channel, whoever watches it or writes, and keeps its rows all the same", async () => {
        // (Every channel this context is asked for, by name.)
        const opened: string[] = [];
        vi.stubGlobal(
            "BroadcastChannel",
            class {
                constructor(name: string) {
                    opened.push(name);
                }
                postMessage() {}
                addEventListener() {}
            },
        );
        try {
            const store = createTableStore("alice", memoryBackend());
            const stop = store.watch("contacts", () => undefined);
            expect(await store.apply("contacts", [write("Contact", "B0B0", "11")], CONTACT)).toBe(true);
            expect(await store.get("contacts", "Contact", "B0B0", "shared")).toBe("11");
            stop();
            expect(opened).toEqual([]);
        } finally {
            vi.unstubAllGlobals();
        }
    });
});
