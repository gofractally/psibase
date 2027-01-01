// @vitest-environment node
// THE STAND-INS THE TESTS SHARE (browser.testkit.ts) DO WHAT A BROWSER DOES, as far as the tests lean on them. Each
// line here was seen to fail with the stand-in turned: a test over a stand-in that keeps nothing apart, ends no
// cookie or removes none would hold whatever the vault's code did.
import { describe, expect, it } from "vitest";

import { fakeIndexedDB, fakeIndexedDBOver, fakeJar, JAR_THREW, newStorage, rowsOf } from "./browser.testkit";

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
        expect(await run(held, "held", (s) => s.get("a handle"))).toEqual(entry);
        expect(await run(held, "held", (s) => s.get("its own id"))).toBeUndefined();
        expect(await run(vaults, "vaults", (s) => s.get("own-page"))).toEqual({ id: "own-page", at: 1 });
        expect(await run(vaults, "vaults", (s) => s.get("a handle"))).toBeUndefined();
        // (As the browser: a key beside a row that has its own, and none beside a row that has none, are refused.)
        expect(() => (vaults.transaction("vaults").objectStore() as Store).put({ id: "x" }, "beside")).toThrow("DataError");
        expect(() => (held.transaction("held").objectStore() as Store).put({ until: 1 })).toThrow("DataError");
        // ANOTHER DOCUMENT OVER THE SAME STORAGE finds the rows, and makes nothing anew.
        const again = await opened(fakeIndexedDB(stored), "psibase-passkey", "held", undefined, made);
        expect(await run(again, "held", (s) => s.get("a handle"))).toEqual(entry);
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

    it("A ROW IS COPIED ON ITS WAY IN AND ON ITS WAY OUT, as the browser copies it: what the one who handed it in changes afterwards is not kept, nor what a reader changes in the row it was handed, nor what a cursor's reader changes; only a write is. And A KEY THE BROWSER WILL NOT EXPORT comes through the copy and still opens what it sealed", async () => {
        const stored = newStorage();
        const db = await opened(fakeIndexedDB(stored), "psibase-vault", "vaults", "id", { times: 0 });
        const handedIn = { id: "alice", wrappers: [{ n: 1 }], provisional: true as boolean | undefined };
        const writing = run(db, "vaults", (s) => s.put(handedIn));
        // (Changed as soon as it was handed in, before the transaction has had its turn: the copy was made at the call.)
        handedIn.wrappers.push({ n: 2 });
        await writing;
        const kept = () => rowsOf(stored, "psibase-vault", "vaults").get("alice");
        expect(kept()).toEqual({ id: "alice", wrappers: [{ n: 1 }], provisional: true });
        // A READER CHANGES THE ROW IT WAS HANDED IN PLACE (a field taken out, a list added to) AND WRITES NOTHING.
        const read = await run<typeof handedIn>(db, "vaults", (s) => s.get("alice"));
        delete read.provisional;
        read.wrappers.push({ n: 3 });
        expect(kept()).toEqual({ id: "alice", wrappers: [{ n: 1 }], provisional: true });
        expect(await run(db, "vaults", (s) => s.get("alice"))).toEqual({ id: "alice", wrappers: [{ n: 1 }], provisional: true });
        // (The same for the row a cursor hands out.)
        await new Promise<void>((resolve) => {
            const tx = db.transaction("vaults");
            const cursor = (tx.objectStore() as Store).openCursor();
            cursor.onsuccess = () => void ((cursor.result as { value: typeof handedIn } | null)?.value.wrappers.push({ n: 4 }));
            tx.oncomplete = () => resolve();
        });
        expect(kept()).toEqual({ id: "alice", wrappers: [{ n: 1 }], provisional: true });
        // WRITTEN, it is kept.
        await run(db, "vaults", (s) => s.put(read));
        expect(kept()).toEqual({ id: "alice", wrappers: [{ n: 1 }, { n: 3 }] });
        // (A row that is ADDED is copied as one that is put.)
        const added = { id: "carol", wrappers: [{ n: 1 }] };
        const adding = new Promise<void>((resolve) => {
            const tx = db.transaction("vaults");
            (tx.objectStore() as { add(row: unknown): unknown }).add(added);
            tx.oncomplete = () => resolve();
        });
        added.wrappers.push({ n: 2 });
        await adding;
        expect(rowsOf(stored, "psibase-vault", "vaults").get("carol")).toEqual({ id: "carol", wrappers: [{ n: 1 }] });
        // A KEY THAT CANNOT BE EXPORTED, kept in a row with bytes it sealed (the vault's unlocked cache is such a row): read back, it opens them.
        const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
        const iv = crypto.getRandomValues(new Uint8Array(12));
        const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, new Uint8Array([1, 2, 3]));
        await run(db, "vaults", (s) => s.put({ id: "bob", cache: { key, iv, data } }));
        const { cache: back } = await run<{ cache: { key: CryptoKey; iv: Uint8Array<ArrayBuffer>; data: ArrayBuffer } }>(db, "vaults", (s) => s.get("bob"));
        expect(back.key).not.toBe(key);
        expect(back.key.extractable).toBe(false);
        expect([...new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: back.iv }, back.key, back.data))]).toEqual([1, 2, 3]);
    });
});

describe("the database keeps one transaction's steps together", () => {
    type Asked = { result: unknown; onsuccess?: () => void };
    type Steps = { get(key: string): Asked; put(row: unknown): Asked; add(row: unknown): Asked };
    /** A row's count read and written one higher IN ONE TRANSACTION: the write is made inside the read's answer. Done when the transaction is. */
    const countedUp = (db: Database, id: string) =>
        new Promise<void>((resolve) => {
            const tx = db.transaction("vaults");
            const s = tx.objectStore() as Steps;
            const read = s.get(id);
            read.onsuccess = () => void s.put({ id, n: (read.result as { n: number }).n + 1 });
            tx.oncomplete = () => resolve();
        });

    it("A READ ANSWERS THROUGH `onsuccess`, AND A WRITE MADE THERE IS OF THE SAME TRANSACTION: of two that each read a count and write it one higher, made one right after the other, NEITHER READS BETWEEN THE OTHER'S READ AND WRITE (the count goes up by two), also across two documents over the same storage; and a transaction's `oncomplete` comes after its last write", async () => {
        const stored = newStorage();
        const db = await opened(fakeIndexedDB(stored), "psibase-vault", "vaults", "id", { times: 0 });
        const other = await opened(fakeIndexedDB(stored), "psibase-vault", "vaults", "id", { times: 0 });
        await run(db, "vaults", (s) => s.put({ id: "alice", n: 0 }));
        await Promise.all([countedUp(db, "alice"), countedUp(db, "alice")]);
        expect(rowsOf(stored, "psibase-vault", "vaults").get("alice")).toEqual({ id: "alice", n: 2 });
        await Promise.all([countedUp(db, "alice"), countedUp(other, "alice"), countedUp(db, "alice")]);
        expect(rowsOf(stored, "psibase-vault", "vaults").get("alice")).toEqual({ id: "alice", n: 5 });
        // (What a transaction wrote is there as it says that it is done.)
        const tx = db.transaction("vaults");
        const s = tx.objectStore() as Steps;
        const read = s.get("alice");
        read.onsuccess = () => void s.put({ id: "alice", n: 40 });
        const atItsEnd = await new Promise((resolve) => {
            tx.oncomplete = () => resolve(rowsOf(stored, "psibase-vault", "vaults").get("alice"));
        });
        expect(atItsEnd).toEqual({ id: "alice", n: 40 });
    });

    it("A TRANSACTION THAT FAILS TAKES BACK WHAT IT WROTE BEFORE: a row written, then a row added over one that is there: `onerror` and `onabort`, no `oncomplete`, and the first row is not kept", async () => {
        const stored = newStorage();
        const db = await opened(fakeIndexedDB(stored), "psibase-vault", "vaults", "id", { times: 0 });
        await run(db, "vaults", (s) => s.put({ id: "alice", n: 1 }));
        const said: string[] = [];
        await new Promise<void>((resolve) => {
            const tx = db.transaction("vaults");
            const s = tx.objectStore() as Steps;
            s.put({ id: "bob", n: 2 });
            s.put({ id: "alice", n: 7 });
            s.add({ id: "alice", n: 3 });
            tx.oncomplete = () => void said.push("complete");
            tx.onerror = () => void said.push("error");
            tx.onabort = () => (said.push("abort"), resolve());
        });
        expect(said).toEqual(["error", "abort"]);
        expect([...rowsOf(stored, "psibase-vault", "vaults")]).toEqual([["alice", { id: "alice", n: 1 }]]);
        // (And the database goes on: the next transaction has its turn.)
        await run(db, "vaults", (s) => s.put({ id: "carol", n: 4 }));
        expect([...rowsOf(stored, "psibase-vault", "vaults").keys()]).toEqual(["alice", "carol"]);
    });

    it("A REQUEST IS MADE AS ITS TRANSACTION IS MADE OR INSIDE ONE OF ITS ANSWERS: one made after an `await` is refused, as the browser refuses it, and what the transaction did before stands", async () => {
        const stored = newStorage();
        const db = await opened(fakeIndexedDB(stored), "psibase-vault", "vaults", "id", { times: 0 });
        const tx = db.transaction("vaults");
        const s = tx.objectStore() as Steps;
        const read = s.get("alice");
        const answered = new Promise<void>((resolve) => {
            read.onsuccess = () => resolve();
        });
        s.put({ id: "alice", n: 1 });
        await answered;
        expect(() => s.put({ id: "alice", n: 2 })).toThrow("TransactionInactiveError");
        await run(db, "vaults", (st) => st.get("alice"));
        expect(rowsOf(stored, "psibase-vault", "vaults").get("alice")).toEqual({ id: "alice", n: 1 });
    });

    it("FOR A TEST THAT KEEPS THE ROWS ITSELF (`fakeIndexedDBOver`): whatever the database and its store are called, the rows are the test's own, each under its `id`, and they are kept by the same transactions", async () => {
        const rows = new Map<string, unknown>();
        const db = await opened(fakeIndexedDBOver(rows), "psibase-vault@https://home.example.test", "vaults", "id", { times: 0 });
        const other = await opened(fakeIndexedDBOver(rows), "psibase-vault", "vaults", "id", { times: 0 });
        await run(db, "vaults", (s) => s.put({ id: "alice", n: 0 }));
        await Promise.all([countedUp(db, "alice"), countedUp(other, "alice")]);
        expect([...rows]).toEqual([["alice", { id: "alice", n: 2 }]]);
    });

    it("THAT TEST IS TOLD OF EACH ROW AS IT IS ABOUT TO BE READ, and what it changes then is what the read finds; AND ANOTHER OBJECT STORE (what a passkey unlocked) keeps rows of its own, not among the test's, which the next document over the same rows finds", async () => {
        const rows = new Map<string, unknown>([["alice", { id: "alice", n: 1 }]]);
        const told: string[] = [];
        const db = await opened(
            fakeIndexedDBOver(rows, (id) => {
                told.push(id);
                rows.set(id, { id, n: 9 });
            }),
            "psibase-vault",
            "vaults",
            "id",
            { times: 0 },
        );
        expect(await run(db, "vaults", (s) => s.get("alice"))).toEqual({ id: "alice", n: 9 });
        expect(told).toEqual(["alice"]);
        const held = await opened(fakeIndexedDBOver(rows), "psibase-passkey", "held", undefined, { times: 0 });
        await run(held, "held", (s) => s.put({ until: 7 }, "a handle"));
        expect([...rows.keys()]).toEqual(["alice"]);
        const made = { times: 0 };
        const next = await opened(fakeIndexedDBOver(rows), "psibase-passkey", "held", undefined, made);
        expect(await run(next, "held", (s) => s.get("a handle"))).toEqual({ until: 7 });
        expect(made.times).toBe(0);
        // (A document over other rows finds none of it.)
        const apart = await opened(fakeIndexedDBOver(new Map()), "psibase-passkey", "held", undefined, { times: 0 });
        expect(await run(apart, "held", (s) => s.get("a handle"))).toBeUndefined();
    });

    it("WHERE A TEST HAS THE STORE FAIL (a row not written, a row not taken out): the transaction ends with the test's error, the row is as it was, and every other request goes through", async () => {
        const stored = newStorage();
        const FAILED = new Error("the store failed: delete alice");
        const db = await opened(
            fakeIndexedDB(stored, (op, key) => (op === "delete" && key === "alice" ? FAILED : op === "put" && key === "bob" ? new Error("the store failed: put bob") : undefined)),
            "psibase-vault",
            "vaults",
            "id",
            { times: 0 },
        );
        /** One request in a transaction of its own: nothing where it went through, or the error its transaction ended with. */
        const ended = (op: (s: Store) => unknown) =>
            new Promise<unknown>((resolve) => {
                const tx = db.transaction("vaults");
                op(tx.objectStore() as Store);
                tx.oncomplete = () => resolve(undefined);
                tx.onerror = () => resolve(tx.error);
            });
        expect(await ended((s) => s.put({ id: "alice", n: 1 }))).toBeUndefined();
        expect(await ended((s) => s.delete("alice"))).toBe(FAILED);
        expect(await ended((s) => s.put({ id: "bob", n: 2 }))).toEqual(new Error("the store failed: put bob"));
        expect(await ended((s) => s.delete("carol"))).toBeUndefined();
        expect([...rowsOf(stored, "psibase-vault", "vaults")]).toEqual([["alice", { id: "alice", n: 1 }]]);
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

    it("A TEST IS TOLD AS A DOCUMENT IS ABOUT TO READ ITS COOKIES, and what another document writes then is what that read finds; a write tells it nothing, nor does a document the jar is not shown to, nor the test's own looks", () => {
        const jar = fakeJar();
        const [document, other, blind] = [jar.document(), jar.document(), jar.document(true)];
        document.cookie = `__Host-VE-alice=2; ${WRITE}; Max-Age=34560000`;
        let told = 0;
        jar.reads = () => {
            ++told;
            jar.reads = undefined;
            other.cookie = `__Host-VE-alice=3; ${WRITE}; Max-Age=34560000`;
        };
        document.cookie = `__Host-VE-bob=4; ${WRITE}; Max-Age=34560000`;
        expect([blind.cookie, jar.value("__Host-VE-alice"), jar.names().length, told]).toEqual(["", "2", 2, 0]);
        expect([document.cookie, told]).toEqual(["__Host-VE-alice=3; __Host-VE-bob=4", 1]);
    });

    it("A TEST IS TOLD AS A DOCUMENT IS ABOUT TO WRITE A COOKIE, and what another document writes then is what that write lands on: of two writes of one cookie the later is this document's, and a cookie of another name is there beside it", () => {
        const jar = fakeJar();
        const [document, other] = [jar.document(), jar.document()];
        jar.writes = () => {
            jar.writes = undefined;
            other.cookie = `__Host-VE-alice=3; ${WRITE}; Max-Age=34560000`;
            other.cookie = `__Host-VE-bob=4; ${WRITE}; Max-Age=34560000`;
        };
        document.cookie = `__Host-VE-alice=2; ${WRITE}; Max-Age=34560000`;
        expect(document.cookie).toBe("__Host-VE-alice=2; __Host-VE-bob=4");
    });

    it("IT IS TOLD OF EVERY WRITE OF SUCH A DOCUMENT, a removal among them, and whatever the browser then does with the write; a read tells it nothing, nor does a document the jar is not shown to, nor the test's own hands", () => {
        const jar = fakeJar();
        const [document, blind] = [jar.document(), jar.document(true)];
        const told: string[] = [];
        let doing = "";
        jar.writes = () => void told.push(doing);
        const does = (what: string, act: () => unknown) => {
            doing = what;
            try {
                act();
            } catch {
                // A write the browser refused with an error: the jar's own case above holds that it does.
            }
        };
        does("a write", () => (document.cookie = `__Host-VE-alice=2; ${WRITE}; Max-Age=34560000`));
        does("a read", () => document.cookie);
        does("a write of a document the jar is not shown to", () => (blind.cookie = `__Host-VE-bob=4; ${WRITE}; Max-Age=34560000`));
        does("a write of the test's own hand", () => jar.rewrite("__Host-VE-alice", "3"));
        does("a removal of the test's own hand", () => jar.remove("__Host-VE-alice"));
        does("a removal", () => (document.cookie = `__Host-VE-alice=; ${WRITE}; Max-Age=0`));
        jar.refuses = "writes";
        does("a write the browser keeps nothing of", () => (document.cookie = `__Host-VE-alice=5; ${WRITE}; Max-Age=34560000`));
        jar.refuses = "throws";
        does("a write the browser refuses with an error", () => (document.cookie = `__Host-VE-alice=6; ${WRITE}; Max-Age=34560000`));
        expect(told).toEqual(["a write", "a removal", "a write the browser keeps nothing of", "a write the browser refuses with an error"]);
    });
});
