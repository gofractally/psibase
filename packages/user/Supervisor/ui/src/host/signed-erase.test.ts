// @vitest-environment node
// ERASING AND THE LOG OF WHAT THIS BROWSER SENT (storage-keys.ts `removeSigned`), on this browser's own stores: the
// tests' in-memory IndexedDB (idb-fake.ts) and a localStorage of a Map. What a real browser's IndexedDB does with the
// same calls is seen on a node (../../e2e/signed-log.mjs), not here.
import { afterEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import { idbSigned } from "./signed-rows";
import { HOST_SIGNED_DB, HOST_SIGNED_PENDING_PREFIX, HOST_SIGNED_READERS, HOST_SIGNED_STORE, clearHostState, eraseHostKept, forgetHostSession } from "./storage-keys";

const CHAIN = "c".repeat(64);

/** A localStorage of a Map: as much as the remover uses. */
const storageOf = (items: Record<string, string>) => {
    const kept = new Map(Object.entries(items));
    return {
        get length() {
            return kept.size;
        },
        key: (i: number) => [...kept.keys()][i] ?? null,
        getItem: (name: string) => kept.get(name) ?? null,
        setItem: (name: string, value: string) => void kept.set(name, value),
        removeItem: (name: string) => void kept.delete(name),
        names: () => [...kept.keys()].sort(),
    };
};

/** A browser that sent two transactions as alice and one as bob, where alice gave two apps leave to read and bob one, with one transaction noted and not yet a row. */
const browser = async () => {
    const fake = fakeIndexedDb();
    const storage = storageOf({ [`${HOST_SIGNED_PENDING_PREFIX}n1`]: "{}", "another-key": "kept" });
    vi.stubGlobal("indexedDB", fake.idb);
    vi.stubGlobal("localStorage", storage);
    await new Promise<void>((resolve, reject) => {
        const open = fake.idb.open(HOST_SIGNED_DB, 1);
        open.onupgradeneeded = () => {
            open.result.createObjectStore(HOST_SIGNED_STORE);
            open.result.createObjectStore(HOST_SIGNED_READERS);
        };
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
            const tx = open.result.transaction([HOST_SIGNED_STORE, HOST_SIGNED_READERS], "readwrite");
            const sent = tx.objectStore(HOST_SIGNED_STORE);
            for (const key of [
                [CHAIN, "alice1", 1000, "a"],
                [CHAIN, "alice1", 2000, "b"],
                [CHAIN, "bob2", 1500, "c"],
            ])
                sent.put({ name: key[3] }, key as IDBValidKey);
            const readers = tx.objectStore(HOST_SIGNED_READERS);
            for (const key of [
                [CHAIN, "alice1", "activity"],
                [CHAIN, "alice1", "wallet"],
                [CHAIN, "bob2", "activity"],
            ])
                readers.put({ app: key[2], allowed: true, at: 1 }, key);
            tx.oncomplete = () => resolve();
        };
    });
    const rows = () => fake.keys(HOST_SIGNED_DB, HOST_SIGNED_STORE)!.map((key) => (key as unknown[])[3]);
    const readers = () => fake.keys(HOST_SIGNED_DB, HOST_SIGNED_READERS)!.map((key) => `${(key as unknown[])[1]} ${(key as unknown[])[2]}`);
    return { fake, storage, rows, readers };
};

describe("signing out, erasing, and the log of what this browser sent (storage-keys.ts, on this browser's own stores)", () => {
    afterEach(() => vi.unstubAllGlobals());

    it("SIGN-OUT KEEPS IT: the rows, who may read them, and what was noted before a push", async () => {
        const { storage, rows, readers } = await browser();
        await forgetHostSession();
        expect(rows()).toEqual(["a", "b", "c"]);
        expect(readers()).toEqual(["alice1 activity", "alice1 wallet", "bob2 activity"]);
        expect(storage.names()).toEqual(["another-key", `${HOST_SIGNED_PENDING_PREFIX}n1`]);
    });

    it('"ERASE WHAT THIS BROWSER KEPT" REMOVES IT, of every account: every row, every leave, every note; no other item of localStorage', async () => {
        const { storage, rows, readers } = await browser();
        // (And it says that nothing of it was left.)
        expect(await eraseHostKept()).toEqual([]);
        expect(rows()).toEqual([]);
        expect(readers()).toEqual([]);
        expect(storage.names()).toEqual(["another-key"]);
    });

    it("a note of a transaction not yet a row that cannot be removed: the log is said to be left, and its rows and every leave are erased all the same", async () => {
        const { storage, rows, readers } = await browser();
        vi.stubGlobal("localStorage", {
            ...storage,
            get length() {
                return storage.length;
            },
            removeItem: () => {
                throw new Error("refused");
            },
        });
        const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
        try {
            expect(await eraseHostKept()).toEqual(["signed"]);
            expect(said.mock.calls.map((call) => call[0])).toEqual(["client host: a transaction noted before its push could not be removed:"]);
            expect([rows(), readers()]).toEqual([[], []]);
        } finally {
            said.mockRestore();
        }
    });

    it("a network that is another chain now removes it too", async () => {
        const { storage, rows, readers } = await browser();
        await clearHostState();
        expect(rows()).toEqual([]);
        expect(readers()).toEqual([]);
        expect(storage.names()).toEqual(["another-key"]);
    });

    it("one app cleared: that app's leave goes, of every account; the rows are the person's and stay, with the notes and the other apps' leave", async () => {
        const { storage, rows, readers } = await browser();
        await clearHostState("activity");
        expect(rows()).toEqual(["a", "b", "c"]);
        expect(readers()).toEqual(["alice1 wallet"]);
        expect(storage.names()).toEqual(["another-key", `${HOST_SIGNED_PENDING_PREFIX}n1`]);
    });

    it("WHO WATCHES THE LINES IS TOLD WHEN THEY ARE ERASED (the store's own channel, as a writing of a line is said): the list that is then read has no app", async () => {
        // (This origin's BroadcastChannel, as far as the store and the eraser use it.)
        const open = new Map<string, Set<{ heard: (() => void)[] }>>();
        vi.stubGlobal(
            "BroadcastChannel",
            class {
                private me = { heard: [] as (() => void)[] };
                constructor(private name: string) {
                    open.set(name, (open.get(name) ?? new Set()).add(this.me));
                }
                postMessage() {
                    for (const other of open.get(this.name) ?? []) if (other !== this.me) other.heard.forEach((tell) => tell());
                }
                addEventListener(_type: string, tell: () => void) {
                    this.me.heard.push(tell);
                }
                close() {
                    open.get(this.name)?.delete(this.me);
                }
            },
        );
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        const { fake } = await browser();
        const store = idbSigned(fake.idb);
        const told = vi.fn();
        store.watch(told);
        await eraseHostKept();
        expect(told).toHaveBeenCalledTimes(1);
        expect(await store.readers(CHAIN, "alice1")).toEqual([]);
    });

    it("one app cleared: who watches the lines is told of that too", async () => {
        const heard: (() => void)[] = [];
        vi.stubGlobal(
            "BroadcastChannel",
            class {
                constructor(private name: string) {}
                postMessage() {
                    if (this.name === HOST_SIGNED_DB) heard.forEach((tell) => tell());
                }
                addEventListener(_type: string, tell: () => void) {
                    if (this.name === HOST_SIGNED_DB) heard.push(tell);
                }
                close() {}
            },
        );
        const { fake } = await browser();
        const store = idbSigned(fake.idb);
        const told = vi.fn();
        store.watch(told);
        await clearHostState("activity");
        expect(told).toHaveBeenCalledTimes(1);
    });

    it("AN ERASING ALWAYS ENDS: a database that cannot give the two stores is reported and the rest is erased all the same", async () => {
        const fake = fakeIndexedDb();
        // (A database of this name and version that some other code made, without the stores: `open` at the same
        // version runs no upgrade, and `transaction` throws inside the browser's callback.)
        await new Promise<void>((resolve) => {
            const open = fake.idb.open(HOST_SIGNED_DB, 1);
            open.onsuccess = () => resolve();
        });
        vi.stubGlobal("indexedDB", fake.idb);
        vi.stubGlobal("localStorage", storageOf({ [`${HOST_SIGNED_PENDING_PREFIX}n1`]: "{}" }));
        const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
        try {
            // (And the log is named as what was left.)
            expect(await eraseHostKept()).toEqual(["signed"]);
            expect(said.mock.calls.map((call) => call[0])).toEqual(["client host: the log of what this browser sent could not be emptied:"]);
            expect((globalThis.localStorage as unknown as { names(): string[] }).names()).toEqual([]);
        } finally {
            said.mockRestore();
        }
    });
});
