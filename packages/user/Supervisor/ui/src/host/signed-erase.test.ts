// @vitest-environment node
// ERASING AND THE LOG OF WHAT THIS BROWSER SENT (storage-keys.ts `removeSigned`), on this browser's own stores: the
// tests' in-memory IndexedDB (idb-fake.ts) and a localStorage of a Map. What a real browser's IndexedDB does with the
// same calls is seen on a node (../../e2e/signed-log.mjs), not here.
import { afterEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDb } from "./idb-fake";
import {
    HOST_SIGNED_ACCOUNTS,
    HOST_SIGNED_DB,
    HOST_SIGNED_LARGE,
    HOST_SIGNED_LINES,
    HOST_SIGNED_PENDING_PREFIX,
    HOST_SIGNED_READERS,
    HOST_SIGNED_STORE,
    HOST_SIGNED_STORES,
    HOST_SIGNED_VERSION,
    clearHostState,
    eraseHostKept,
    forgetHostSession,
    makeSignedStores,
} from "./storage-keys";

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
        const open = fake.idb.open(HOST_SIGNED_DB, HOST_SIGNED_VERSION);
        open.onupgradeneeded = () => makeSignedStores(open.result);
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
            const tx = open.result.transaction([...HOST_SIGNED_STORES], "readwrite");
            // (What is remembered of a transaction, each account's count and settings, and the list of rows with a large part.)
            tx.objectStore(HOST_SIGNED_LINES).put({ at: 1000, rows: 1 }, [CHAIN, "alice1", Uint8Array.of(1, 2)]);
            tx.objectStore(HOST_SIGNED_LINES).put({ at: 900, rows: 0 }, [CHAIN, "bob2", Uint8Array.of(3, 4)]);
            tx.objectStore(HOST_SIGNED_ACCOUNTS).put({ whole: 2, pruned: 0, remembered: 0, bytes: 600, keep: { keepDays: 30, quota: 0 } }, [CHAIN, "alice1"]);
            tx.objectStore(HOST_SIGNED_LARGE).put(1, [CHAIN, "alice1", 2000, "b"]);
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
    /** How many keys are in each of the other three: remembered lines, accounts, rows with a large part. */
    const beside = () => [HOST_SIGNED_LINES, HOST_SIGNED_ACCOUNTS, HOST_SIGNED_LARGE].map((store) => fake.keys(HOST_SIGNED_DB, store)!.length);
    return { fake, storage, rows, readers, beside };
};

describe("signing out, erasing, and the log of what this browser sent (storage-keys.ts, on this browser's own stores)", () => {
    afterEach(() => vi.unstubAllGlobals());

    it("SIGN-OUT KEEPS IT: the rows, who may read them, and what was noted before a push", async () => {
        const { storage, rows, readers, beside } = await browser();
        await forgetHostSession();
        expect(rows()).toEqual(["a", "b", "c"]);
        expect(readers()).toEqual(["alice1 activity", "alice1 wallet", "bob2 activity"]);
        expect(beside()).toEqual([2, 1, 1]);
        expect(storage.names()).toEqual(["another-key", `${HOST_SIGNED_PENDING_PREFIX}n1`]);
    });

    it('"ERASE WHAT THIS BROWSER KEPT" REMOVES IT, of every account: every row, every leave, every note, AND WHAT IS REMEMBERED of each transaction, the counts and the settings; no other item of localStorage', async () => {
        const { storage, rows, readers, beside } = await browser();
        await eraseHostKept();
        expect(rows()).toEqual([]);
        expect(readers()).toEqual([]);
        expect(beside()).toEqual([0, 0, 0]);
        expect(storage.names()).toEqual(["another-key"]);
    });

    it("a network that is another chain now removes it too", async () => {
        const { storage, rows, readers, beside } = await browser();
        await clearHostState();
        expect(rows()).toEqual([]);
        expect(readers()).toEqual([]);
        expect(beside()).toEqual([0, 0, 0]);
        expect(storage.names()).toEqual(["another-key"]);
    });

    it("one app cleared: that app's leave goes, of every account; the rows are the person's and stay, with the notes and the other apps' leave", async () => {
        const { storage, rows, readers, beside } = await browser();
        await clearHostState("activity");
        expect(rows()).toEqual(["a", "b", "c"]);
        expect(readers()).toEqual(["alice1 wallet"]);
        expect(beside()).toEqual([2, 1, 1]);
        expect(storage.names()).toEqual(["another-key", `${HOST_SIGNED_PENDING_PREFIX}n1`]);
    });

    it("AN ERASING ALWAYS ENDS: a database that cannot give the stores is reported and the rest is erased all the same", async () => {
        const fake = fakeIndexedDb();
        // (A database of this name and version that some other code made, without the stores: `open` at the same
        // version runs no upgrade, and `transaction` throws inside the browser's callback.)
        await new Promise<void>((resolve) => {
            const open = fake.idb.open(HOST_SIGNED_DB, HOST_SIGNED_VERSION);
            open.onsuccess = () => resolve();
        });
        vi.stubGlobal("indexedDB", fake.idb);
        vi.stubGlobal("localStorage", storageOf({ [`${HOST_SIGNED_PENDING_PREFIX}n1`]: "{}" }));
        const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
        try {
            await eraseHostKept();
            expect(said.mock.calls.map((call) => call[0])).toEqual(["client host: the log of what this browser sent could not be emptied:"]);
            expect((globalThis.localStorage as unknown as { names(): string[] }).names()).toEqual([]);
        } finally {
            said.mockRestore();
        }
    });
});
