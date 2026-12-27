// @vitest-environment node
// THE STAND-INS THE TESTS SHARE (browser.testkit.ts) DO WHAT A BROWSER DOES, as far as the tests lean on them. Each
// line here was seen to fail with the stand-in turned: a test over a stand-in that keeps nothing apart, ends no
// cookie or removes none would hold whatever the vault's code did.
import { describe, expect, it } from "vitest";

import { fakeIndexedDB, fakeJar, JAR_THREW, newStorage, rowsOf } from "./browser.testkit";

type Database = ReturnType<ReturnType<typeof fakeIndexedDB>["open"]>["result"];
type Store = {
    get(key: string): { result: unknown };
    put(row: unknown, key?: string): { result: unknown };
    delete(key: string): { result: unknown };
    openCursor(): { result: unknown; onsuccess?: () => void };
};

/** A database opened as the vault's code opens one (store.ts, passkey/held.ts): its one object store is made where the database is new. `made`: counts each making. */
const opened = (db: ReturnType<typeof fakeIndexedDB>, name: string, store: string, keyPath: string | undefined, made: { times: number }): Promise<Database> =>
    new Promise((resolve) => {
        const req = db.open(name);
        req.onupgradeneeded = () => {
            ++made.times;
            req.result.createObjectStore(store, keyPath === undefined ? undefined : { keyPath });
        };
        req.onsuccess = () => resolve(req.result);
    });
/** One request in a transaction of its own, answered when the transaction is done. */
const run = async <T>(db: Database, store: string, op: (s: Store) => { result: unknown }): Promise<T> =>
    new Promise((resolve) => {
        const tx = db.transaction(store);
        const req = op(tx.objectStore() as Store);
        tx.oncomplete = () => resolve(req.result as T);
    });

describe("the database: rows under their own id or under a key given beside them, in databases and stores of their own", () => {
    it("A ROW IS KEPT UNDER THE KEY GIVEN BESIDE IT and found by that key; a store that names a key path keeps a row under its own id; neither finds the other's; opened again, a database is not made again and its rows are there", async () => {
        const stored = newStorage();
        const made = { times: 0 };
        const held = await opened(fakeIndexedDB(stored), "psibase-passkey", "held", undefined, made);
        const vaults = await opened(fakeIndexedDB(stored), "psibase-vault", "vaults", "id", made);
        const entry = { id: "its own id", until: 7 };
        await run(held, "held", (s) => s.put(entry, "a handle"));
        await run(vaults, "vaults", (s) => s.put({ id: "own-page", at: 1 }));
        expect(await run(held, "held", (s) => s.get("a handle"))).toBe(entry);
        expect(await run(held, "held", (s) => s.get("its own id"))).toBeUndefined();
        expect(await run(vaults, "vaults", (s) => s.get("own-page"))).toEqual({ id: "own-page", at: 1 });
        expect(await run(vaults, "vaults", (s) => s.get("a handle"))).toBeUndefined();
        // (As the browser: a key beside a row that has its own, and none beside a row that has none, are refused.)
        expect(() => (vaults.transaction("vaults").objectStore() as Store).put({ id: "x" }, "beside")).toThrow("DataError");
        expect(() => (held.transaction("held").objectStore() as Store).put({ until: 1 })).toThrow("DataError");
        // ANOTHER DOCUMENT OVER THE SAME STORAGE finds the rows, and makes nothing anew.
        const again = await opened(fakeIndexedDB(stored), "psibase-passkey", "held", undefined, made);
        expect(await run(again, "held", (s) => s.get("a handle"))).toBe(entry);
        expect(made.times).toBe(2);
        expect([...rowsOf(stored, "psibase-passkey", "held").keys()]).toEqual(["a handle"]);
        // AND A DOCUMENT WITH STORAGE OF ITS OWN finds none of it.
        const apart = await opened(fakeIndexedDB(newStorage()), "psibase-passkey", "held", undefined, made);
        expect(await run(apart, "held", (s) => s.get("a handle"))).toBeUndefined();
    });

    it("A CURSOR passes each row that was there once, with its key; a row it deletes is gone and the others stay; the transaction is done after the last row, and at once where the handler asks for no further row", async () => {
        const stored = newStorage();
        const db = await opened(fakeIndexedDB(stored), "psibase-passkey", "held", undefined, { times: 0 });
        for (const [key, until] of [["a", 1], ["b", 2], ["c", 3]] as const) await run(db, "held", (s) => s.put({ until }, key));
        const seen: string[] = [];
        await new Promise<void>((resolve) => {
            const tx = db.transaction("held");
            const cursor = (tx.objectStore() as Store).openCursor();
            cursor.onsuccess = () => {
                const row = cursor.result as { key: string; value: { until: number }; delete(): void; continue(): void } | null;
                if (!row) return void seen.push("the end");
                seen.push(`${row.key}:${row.value.until}`);
                if (row.value.until === 2) row.delete();
                row.continue();
            };
            tx.oncomplete = () => resolve();
        });
        expect(seen).toEqual(["a:1", "b:2", "c:3", "the end"]);
        expect([...rowsOf(stored, "psibase-passkey", "held").keys()]).toEqual(["a", "c"]);
        // (A handler that stops at the first row: the transaction is done all the same.)
        const first: string[] = [];
        await new Promise<void>((resolve) => {
            const tx = db.transaction("held");
            const cursor = (tx.objectStore() as Store).openCursor();
            cursor.onsuccess = () => void first.push((cursor.result as { key: string }).key);
            tx.oncomplete = () => resolve();
        });
        expect(first).toEqual(["a"]);
    });

    it("A ROW IS ADDED ONLY WHERE NONE OF ITS KEY IS THERE: the second adding fails its transaction and the first row stays; the keys of everything kept are listed; a deleted row is gone", async () => {
        const stored = newStorage();
        const db = await opened(fakeIndexedDB(stored), "psibase-vault", "vaults", "id", { times: 0 });
        /** Adds a row as ./store.ts `addRecord` does: whether it was kept. */
        const added = (row: { id: string; n: number }) =>
            new Promise<boolean>((resolve) => {
                const tx = db.transaction("vaults");
                (tx.objectStore() as { add(row: unknown): unknown }).add(row);
                tx.oncomplete = () => resolve(true);
                tx.onerror = () => resolve(false);
            });
        expect(await added({ id: "key:alice", n: 1 })).toBe(true);
        expect(await added({ id: "key:alice", n: 2 })).toBe(false);
        expect(await added({ id: "key:bob", n: 3 })).toBe(true);
        expect(await run(db, "vaults", (s) => s.get("key:alice"))).toEqual({ id: "key:alice", n: 1 });
        expect(await run(db, "vaults", (s) => (s as unknown as { getAllKeys(): { result: unknown } }).getAllKeys())).toEqual(["key:alice", "key:bob"]);
        await run(db, "vaults", (s) => s.delete("key:alice"));
        expect(await run(db, "vaults", (s) => s.get("key:alice"))).toBeUndefined();
        expect([...rowsOf(stored, "psibase-vault", "vaults").keys()]).toEqual(["key:bob"]);
    });
});

describe("the cookie jar: it reads what a script writes as a browser reads it, and has a clock of its own", () => {
    const WRITE = "Path=/; Secure; SameSite=Strict";

    it("A WRITE WITH Max-Age=0 TAKES THE COOKIE OUT: it is not read any more, and no cookie of that name with an empty value is left; another cookie stays", () => {
        const jar = fakeJar();
        const document = jar.document();
        document.cookie = `__Host-VH-one=aaa; ${WRITE}; Max-Age=660`;
        document.cookie = `__Host-VE-alice=2; ${WRITE}; Max-Age=34560000`;
        expect(document.cookie).toBe("__Host-VH-one=aaa; __Host-VE-alice=2");
        document.cookie = `__Host-VH-one=; ${WRITE}; Max-Age=0`;
        expect(document.cookie).toBe("__Host-VE-alice=2");
        expect(jar.names()).toEqual(["__Host-VE-alice"]);
    });

    it("THE CLOCK ENDS A COOKIE AT ITS Max-Age, to the second, whatever is written anywhere else; a cookie written with none stays; a value written with the browser's own tools keeps the cookie's time", () => {
        const jar = fakeJar();
        const document = jar.document();
        document.cookie = `__Host-VH-one=aaa; ${WRITE}; Max-Age=660`;
        document.cookie = `plain=1`;
        jar.advance(659_999);
        expect(jar.value("__Host-VH-one")).toBe("aaa");
        jar.rewrite("__Host-VH-one", "bbb");
        expect(document.cookie).toBe("__Host-VH-one=bbb; plain=1");
        jar.advance(1);
        expect(jar.value("__Host-VH-one")).toBeUndefined();
        expect(document.cookie).toBe("plain=1");
    });

    it("A `__Host-` COOKIE IS WRITTEN ONLY WITH `Secure` AND `Path=/` AND NO `Domain`: a write without them changes nothing, and neither does a removal without them", () => {
        const jar = fakeJar();
        const document = jar.document();
        for (const lacking of ["Path=/; SameSite=Strict", "Secure; SameSite=Strict", "Path=/app; Secure", `${WRITE}; Domain=example.com`]) document.cookie = `__Host-VH-one=aaa; ${lacking}; Max-Age=660`;
        expect(jar.names()).toEqual([]);
        document.cookie = `__Host-VH-one=aaa; ${WRITE}; Max-Age=660`;
        document.cookie = `__Host-VH-one=; Max-Age=0`;
        expect(jar.value("__Host-VH-one")).toBe("aaa");
        document.cookie = `__Host-VH-one=; ${WRITE}; Max-Age=0`;
        expect(jar.names()).toEqual([]);
    });

    it("A BROWSER THAT KEEPS NO WRITE keeps none; one that does not take a cookie out keeps what was written; A DOCUMENT THE JAR IS NOT SHOWN TO reads nothing and what it writes is not kept, while another document of the host reads it all", () => {
        const jar = fakeJar();
        const [document, blind] = [jar.document(), jar.document(true)];
        jar.refuses = "writes";
        document.cookie = `__Host-VH-one=aaa; ${WRITE}; Max-Age=660`;
        expect(jar.names()).toEqual([]);
        jar.refuses = "removals";
        document.cookie = `__Host-VH-one=aaa; ${WRITE}; Max-Age=660`;
        document.cookie = `__Host-VH-one=; ${WRITE}; Max-Age=0`;
        expect(jar.value("__Host-VH-one")).toBe("aaa");
        jar.refuses = "nothing";
        blind.cookie = `__Host-VH-two=bbb; ${WRITE}; Max-Age=660`;
        expect(blind.cookie).toBe("");
        expect(document.cookie).toBe("__Host-VH-one=aaa");
        jar.remove("__Host-VH-one");
        expect(document.cookie).toBe("");
    });

    it("A BROWSER THAT REFUSES A WRITE WITH AN ERROR throws at every write, a removal among them, and keeps what it had: that is still read", () => {
        const jar = fakeJar();
        const document = jar.document();
        document.cookie = `__Host-VE-alice=2; ${WRITE}; Max-Age=34560000`;
        jar.refuses = "throws";
        expect(() => (document.cookie = `__Host-VE-alice=3; ${WRITE}; Max-Age=34560000`)).toThrow(JAR_THREW);
        expect(() => (document.cookie = `__Host-VE-alice=; ${WRITE}; Max-Age=0`)).toThrow(JAR_THREW);
        expect(document.cookie).toBe("__Host-VE-alice=2");
    });
});
