// @vitest-environment node
// The person's switch "Background transactions" (background-store.ts; ../../../BACKGROUND-SEND.md): what a row
// is, whose it is, who is told of a change, and what signing out and erasing do to it (storage-keys.ts).
// The IndexedDB form runs on a fake of IndexedDB (idb-fake.ts), not on a browser's.
import { afterEach, describe, expect, it, vi } from "vitest";

import { REASON_MAX } from "./background";
import { type BackgroundStore, type Told, idbBackground, memoryBackground } from "./background-store";
import { fakeIndexedDb } from "./idb-fake";
import { idbOutside } from "./outside-store";
import { settleSwitch } from "../sign-in/network-record";
import { HOST_BACKGROUND_DB, HOST_BACKGROUND_STORE, HOST_OUTSIDE_DB, eraseHostKept, forgetHostSession } from "./storage-keys";

const CHAIN = "c0ffee";
const WHY = "To cancel an order at its time.";

/** Contexts of one origin: what one posts, every OTHER one hears. */
const origin = () => {
    const heard: (() => void)[][] = [];
    return (): Told => {
        const mine: (() => void)[] = [];
        heard.push(mine);
        return { post: () => heard.filter((other) => other !== mine).forEach((other) => other.forEach((tell) => tell())), listen: (tell) => void mine.push(tell) };
    };
};

const forms: [string, () => BackgroundStore][] = [
    ["in memory", () => memoryBackground()],
    ["in IndexedDB", () => idbBackground(fakeIndexedDb().idb, () => undefined)],
];

describe.each(forms)("the background switch, %s", (_form, make) => {
    it("an app that never asked has no row; asked and allowed it is on, with the app's reason and the time", async () => {
        const store = make();
        expect(await store.get(CHAIN, "alice1", "ex")).toBeUndefined();
        expect(await store.list(CHAIN, "alice1")).toEqual([]);
        const before = Date.now();
        await store.set(CHAIN, "alice1", "ex", true, WHY);
        const row = await store.get(CHAIN, "alice1", "ex");
        expect(row).toEqual({ app: "ex", on: true, reason: WHY, at: expect.any(Number) });
        expect(row!.at).toBeGreaterThanOrEqual(before);
    });

    it('"Not now" is a row that is off: asked, and not on', async () => {
        const store = make();
        await store.set(CHAIN, "alice1", "ex", false, WHY);
        expect(await store.get(CHAIN, "alice1", "ex")).toEqual({ app: "ex", on: false, reason: WHY, at: expect.any(Number) });
    });

    it("the switch written without a reason keeps the reason the app gave", async () => {
        const store = make();
        await store.set(CHAIN, "alice1", "ex", false, WHY);
        await store.set(CHAIN, "alice1", "ex", true);
        expect(await store.get(CHAIN, "alice1", "ex")).toMatchObject({ on: true, reason: WHY });
        await store.set(CHAIN, "alice1", "ex", false);
        expect(await store.get(CHAIN, "alice1", "ex")).toMatchObject({ on: false, reason: WHY });
    });

    it("lists the apps that asked, by name, each with its switch", async () => {
        const store = make();
        await store.set(CHAIN, "alice1", "tokens", false, "b");
        await store.set(CHAIN, "alice1", "ex", true, "a");
        expect((await store.list(CHAIN, "alice1")).map(({ app, on, reason }) => ({ app, on, reason }))).toEqual([
            { app: "ex", on: true, reason: "a" },
            { app: "tokens", on: false, reason: "b" },
        ]);
    });

    it("ANOTHER ACCOUNT ON THE SAME DEVICE DOES NOT SEE IT, nor the same account on another network", async () => {
        const store = make();
        await store.set(CHAIN, "alice1", "ex", true, WHY);
        expect(await store.get(CHAIN, "bob2", "ex")).toBeUndefined();
        expect(await store.list(CHAIN, "bob2")).toEqual([]);
        expect(await store.get("beef", "alice1", "ex")).toBeUndefined();
        expect(await store.list("beef", "alice1")).toEqual([]);
        // And bob's own answer is his: alice's stays as she left it.
        await store.set(CHAIN, "bob2", "ex", false, WHY);
        expect(await store.get(CHAIN, "alice1", "ex")).toMatchObject({ on: true });
    });

    it("takes an app's name and plain words of at most the stated length, and nothing else", async () => {
        const store = make();
        await expect(store.set(CHAIN, "alice1", "Not An App", true, WHY)).rejects.toThrow(/is not an app/);
        await expect(store.set(CHAIN, "alice1", "ex", true, "x".repeat(REASON_MAX + 1))).rejects.toThrow(`more than ${REASON_MAX} characters`);
        await expect(store.set(CHAIN, "alice1", "ex", true, "two\nlines")).rejects.toThrow(/not plain text/);
        await expect(store.set(CHAIN, "alice1", "ex", true, "  ")).rejects.toThrow(/no words/);
        expect(await store.list(CHAIN, "alice1")).toEqual([]);
        await store.set(CHAIN, "alice1", "ex", true, "x".repeat(REASON_MAX));
        expect((await store.get(CHAIN, "alice1", "ex"))!.reason).toHaveLength(REASON_MAX);
    });

    it("who watches is told of every write, and of none after they stop", async () => {
        const store = make();
        const told = vi.fn();
        const stop = store.watch(told);
        await store.set(CHAIN, "alice1", "ex", true, WHY);
        expect(told).toHaveBeenCalledTimes(1);
        await store.set(CHAIN, "alice1", "ex", false);
        expect(told).toHaveBeenCalledTimes(2);
        stop();
        await store.set(CHAIN, "alice1", "ex", true);
        expect(told).toHaveBeenCalledTimes(2);
    });
});

describe("the background switch in IndexedDB", () => {
    it("is one row for [chain id, user, app]", async () => {
        const fake = fakeIndexedDb();
        const store = idbBackground(fake.idb, () => undefined);
        await store.set(CHAIN, "alice1", "ex", true, WHY);
        await store.set(CHAIN, "alice1", "ex", false);
        await store.set(CHAIN, "bob2", "ex", true, WHY);
        expect(fake.keys(HOST_BACKGROUND_DB, HOST_BACKGROUND_STORE)).toEqual([
            [CHAIN, "alice1", "ex"],
            [CHAIN, "bob2", "ex"],
        ]);
    });

    it("a write in one context (a host in a worker) is told to who watches in another (the dock's frame), and what is read there is the row", async () => {
        const fake = fakeIndexedDb();
        const context = origin();
        const worker = idbBackground(fake.idb, context);
        const frame = idbBackground(fake.idb, context);
        const read: unknown[] = [];
        let reading: Promise<unknown> = Promise.resolve();
        frame.watch(() => void (reading = frame.list(CHAIN, "alice1").then((rows) => read.push(rows.map(({ app, on }) => ({ app, on }))))));
        await worker.set(CHAIN, "alice1", "ex", true, WHY);
        await reading;
        expect(read).toEqual([[{ app: "ex", on: true }]]);
    });

    it("a row that does not say `on: true` is off", async () => {
        const fake = fakeIndexedDb();
        const store = idbBackground(fake.idb, () => undefined);
        await store.set(CHAIN, "alice1", "ex", true, WHY);
        // Something else wrote the row: only the one value is on.
        const db = await new Promise<IDBDatabase>((resolve) => {
            const open = fake.idb.open(HOST_BACKGROUND_DB, 1);
            open.onsuccess = () => resolve(open.result);
        });
        await new Promise<void>((resolve) => {
            const tx = db.transaction(HOST_BACKGROUND_STORE, "readwrite");
            tx.objectStore(HOST_BACKGROUND_STORE).put({ on: "yes", reason: 7 }, [CHAIN, "alice1", "ex"]);
            tx.oncomplete = () => resolve();
        });
        expect(await store.get(CHAIN, "alice1", "ex")).toEqual({ app: "ex", on: false, reason: "", at: 0 });
        expect(await store.list(CHAIN, "alice1")).toEqual([{ app: "ex", on: false, reason: "", at: 0 }]);
    });
});

describe("signing out, erasing, and the background switch (storage-keys.ts, on this browser's own stores)", () => {
    afterEach(() => vi.unstubAllGlobals());

    /** A browser with alice's and bob's switches and one outside host of alice's. */
    const browser = async () => {
        const fake = fakeIndexedDb();
        vi.stubGlobal("indexedDB", fake.idb);
        const store = idbBackground(fake.idb, () => undefined);
        await store.set(CHAIN, "alice1", "ex", true, WHY);
        await store.set(CHAIN, "alice1", "tokens", false, WHY);
        await store.set(CHAIN, "bob2", "ex", true, WHY);
        await idbOutside(fake.idb).set(CHAIN, "alice1", "ex", "ex", "provider.example", true);
        const switches = async () => [...(await store.list(CHAIN, "alice1")), ...(await store.list(CHAIN, "bob2"))].map(({ app, on }) => `${app} ${on ? "on" : "off"}`);
        return { fake, store, switches };
    };

    it("SIGN-OUT KEEPS IT: the switches are as they were, for the next sign-in", async () => {
        const { switches } = await browser();
        await forgetHostSession();
        expect(await switches()).toEqual(["ex on", "tokens off", "ex on"]);
    });

    it('"ERASE WHAT THIS BROWSER KEPT" REMOVES IT, of every account, with the list of outside hosts', async () => {
        const { fake, switches } = await browser();
        // (And it says that nothing of them was left.)
        expect(await eraseHostKept()).toEqual([]);
        expect(await switches()).toEqual([]);
        expect(fake.keys(HOST_BACKGROUND_DB, HOST_BACKGROUND_STORE)).toEqual([]);
        expect(await idbOutside(fake.idb).list(CHAIN, "alice1")).toEqual([]);
    });

    it.each([
        ["the switches' database", HOST_BACKGROUND_DB, "client host: the background switches could not be emptied:"],
        ["the database of the list of outside hosts", HOST_OUTSIDE_DB, "client host: the list of outside hosts could not be emptied:"],
    ])("AN ERASING ALWAYS ENDS: %s that cannot give its store is said to be left (the person's settings), in the console too, and the erasing ends", async (_what, database, line) => {
        const fake = fakeIndexedDb();
        // (A database of this name and version that some other code made, without the store: `transaction` throws inside the browser's callback.)
        await new Promise<void>((resolve) => {
            const open = fake.idb.open(database, 1);
            open.onsuccess = () => resolve();
        });
        vi.stubGlobal("indexedDB", fake.idb);
        const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
        try {
            expect(await eraseHostKept()).toEqual(["outside"]);
            expect(said.mock.calls.map((call) => call[0])).toEqual([line]);
        } finally {
            said.mockRestore();
        }
    });

    it("A NETWORK THAT IS ANOTHER CHAIN NOW KEEPS IT (the sign-in pages' switch, on this browser's own stores): the switches are as they were", async () => {
        const { switches } = await browser();
        const record = new Map([["network", "ab".repeat(32)]]);
        const changed = await settleSwitch({ record: { getItem: (key) => record.get(key) ?? null, setItem: (key, id) => void record.set(key, id) }, key: "network", chainId: async () => new Uint8Array(32).fill(0xcd), signIn: () => undefined });
        expect(changed).toBe(true);
        // FAULT (the switch erases what the apps saved, as it did): red here, none left.
        expect(await switches()).toEqual(["ex on", "tokens off", "ex on"]);
    });

    it("who watches the switches is told when they are erased", async () => {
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
        const fake = fakeIndexedDb();
        vi.stubGlobal("indexedDB", fake.idb);
        const store = idbBackground(fake.idb);
        await store.set(CHAIN, "alice1", "ex", true, WHY);
        const told = vi.fn();
        store.watch(told);
        await eraseHostKept();
        expect(told).toHaveBeenCalledTimes(1);
        expect(await store.list(CHAIN, "alice1")).toEqual([]);
    });
});
