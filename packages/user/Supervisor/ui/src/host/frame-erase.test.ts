// "ERASE WHAT THIS BROWSER KEPT" AS IT REACHES THE SUPERVISOR'S FRAME (frame.ts; erase-dock.ts;
// gofractally/psibase#3342): the dock's word erases THIS DOCUMENT'S OWN STORAGE and is answered, to the window that
// sent it, only when that is done; from any other window, origin or channel nothing is erased.
// (The rule by itself: erase-dock.test.ts. The erasing: storage-kept.test.ts. IndexedDB is ./idb-fake.ts.)
import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { idbBackground } from "./background-store";
import { fakeIndexedDb } from "./idb-fake";
import { idbOutside } from "./outside-store";
import { HOST_BACKGROUND_DB, HOST_TABLES_DB, HOST_TABLES_VERSION } from "./storage-keys";

vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("../sign-in/device", async (original) => ({ ...(await original<typeof import("../sign-in/device")>()), accountFor: () => "alice" }));
vi.mock("./session-reader", () => ({ readSession: async () => ({ ok: false, why: "not read in this test" }) }));

const NETWORK = "net.example:8443";
const CHAIN = "c0ffee";
const DOCK = `https://home.${NETWORK}`;
const MINE = `https://supervisor.${NETWORK}`;

/** This document's storage, for the test that runs (a fresh one each). */
let idb = fakeIndexedDb();
const rowsKept = () => idb.keys(HOST_TABLES_DB, "rows")?.length;
/** A window as the frame sees it: what was posted to it, and how many of the plugins' rows this document kept AT THAT MOMENT (none: the database is gone). */
const aWindow = () => {
    const got: { message: any; to: string; rowsThen: number | undefined }[] = [];
    return { got, window: { postMessage: (message: unknown, to: string) => void got.push({ message, to, rowsThen: rowsKept() }) } as unknown as Window };
};
/** THE DOCK'S TOP PAGE: this frame's parent, and the top window. */
const dock = aWindow();

/** A page's `/host.html` frame serves the pages of ONE origin: here, one frame for each origin that speaks. */
let frameOf: (origin: string) => (event: MessageEvent) => void;
beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`${MINE}/host.html?host=frame`);
    // (This document's origin, as a browser has it; its parent and top; its IndexedDB, whichever the test that runs made.)
    Object.defineProperty(window, "origin", { configurable: true, value: MINE });
    Object.defineProperty(window, "parent", { configurable: true, value: dock.window });
    Object.defineProperty(window, "top", { configurable: true, value: dock.window });
    Object.defineProperty(window, "indexedDB", { configurable: true, get: () => idb.idb });
    // (No other context is told here.)
    vi.stubGlobal("BroadcastChannel", undefined);
    const { createClientPluginHost } = await import("./frame");
    const frames = new Map<string, (event: MessageEvent) => void>();
    frameOf = (origin) => {
        if (!frames.has(origin)) frames.set(origin, createClientPluginHost({ identity: async () => ({ user: "alice", token: "t" }) } as never, Promise.resolve(CHAIN)).handle);
        return frames.get(origin)!;
    };
});
afterAll(() => vi.unstubAllGlobals());

/** WHAT THIS DOCUMENT KEEPS before each test: a row of a plugin's table, one outside host and one background switch of alice's. */
beforeEach(async () => {
    idb = fakeIndexedDb();
    dock.got.length = 0;
    await new Promise<void>((resolve) => {
        // (As the host keeps a plugin's row: the database at its version, a key's bytes, a row's bytes.)
        const open = idb.idb.open(HOST_TABLES_DB, HOST_TABLES_VERSION);
        open.onupgradeneeded = () => open.result.createObjectStore("rows");
        open.onsuccess = () => {
            const tx = open.result.transaction("rows", "readwrite");
            tx.objectStore("rows").put(new TextEncoder().encode("carol"), [CHAIN, "alice", "contacts", "people", new Uint8Array([0x6b]).buffer]);
            tx.oncomplete = () => resolve();
        };
    });
    await idbOutside(idb.idb).set(CHAIN, "alice", "ex", "ex", "provider.example", true);
    await idbBackground(idb.idb, () => undefined).set(CHAIN, "alice", "ex", true, "Cancel your orders when they expire");
});
/** How many of each this document keeps now (the rows: none, where the database itself is gone). */
const kept = async () => [rowsKept(), (await idbOutside(idb.idb).list(CHAIN, "alice")).length, (await idbBackground(idb.idb, () => undefined).list(CHAIN, "alice")).length];

/** The word, from the page at `origin` in the window `source`, on `channel`. */
const erase = (origin: string, source: Window, id: number, channel = "dock") => frameOf(origin)({ data: { type: CLIENT_PLUGIN_REQUEST, channel, action: "erase-kept", id }, origin, source } as unknown as MessageEvent);
/** The answer to the word `id`, posted to `to`, when it has come. */
const answerTo = (to: ReturnType<typeof aWindow>, id: number) =>
    vi.waitFor(() => {
        const found = to.got.filter((g) => g.message.type === CLIENT_PLUGIN_MESSAGE && g.message.id === id);
        expect(found).toHaveLength(1);
        return found[0];
    });

describe("the dock's top page says `erase-kept` on its own channel", () => {
    it("THIS DOCUMENT'S OWN STORAGE IS ERASED: the plugins' rows and their database, the list of outside hosts, the background switches", async () => {
        erase(DOCK, dock.window, 41);
        await answerTo(dock, 41);
        expect(await kept()).toEqual([undefined, 0, 0]);
    });
    it("it is answered that all of it is gone: to the window that sent it, at the dock's origin, on that channel, with the word's id", async () => {
        erase(DOCK, dock.window, 42);
        const answer = await answerTo(dock, 42);
        expect(answer.to).toBe(DOCK);
        expect(answer.message).toEqual({ type: CLIENT_PLUGIN_MESSAGE, channel: "dock", action: "reply", id: 42, ok: true, payload: { kind: "reply", id: 42, ok: true } });
    });
    it("THE ANSWER COMES ONLY AFTER: when it is posted, nothing of the plugins' tables is left in this document", async () => {
        erase(DOCK, dock.window, 43);
        // (Nothing is said in the turn the word came in.)
        expect(dock.got).toEqual([]);
        expect((await answerTo(dock, 43)).rowsThen).toBeUndefined();
    });
    it("a part that could not be emptied is answered as a failure that names it, and the rest is gone", async () => {
        // (A switches' database of the name and version that cannot give its store.)
        idb = fakeIndexedDb();
        await new Promise<void>((resolve) => {
            const open = idb.idb.open(HOST_BACKGROUND_DB, 1);
            open.onsuccess = () => resolve();
        });
        await idbOutside(idb.idb).set(CHAIN, "alice", "ex", "ex", "provider.example", true);
        const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
        try {
            erase(DOCK, dock.window, 44);
            expect((await answerTo(dock, 44)).message.payload).toEqual({ kind: "reply", id: 44, ok: false, why: "not-erased", left: ["outside"] });
            expect((await idbOutside(idb.idb).list(CHAIN, "alice")).length).toBe(0);
        } finally {
            said.mockRestore();
        }
    });
});

describe("from anybody else, and on any other channel: nothing is erased", () => {
    const refused = (id: number) => ({ kind: "reply", id, ok: false, why: "not-the-dock" });

    it("an app's page that frames a host of its own (this frame's parent, at the app's origin)", async () => {
        const ex = `https://ex.${NETWORK}`;
        erase(ex, dock.window, 51);
        const answer = await answerTo(dock, 51);
        expect([answer.to, answer.message.payload]).toEqual([ex, refused(51)]);
        expect(await kept()).toEqual([1, 1, 1]);
    });
    it("a page of the dock's origin in a window that is not this frame's parent (another frame of the dock, another tab)", async () => {
        const other = aWindow();
        erase(DOCK, other.window, 52);
        expect((await answerTo(other, 52)).message.payload).toEqual(refused(52));
        expect(await kept()).toEqual([1, 1, 1]);
        // (And the dock's top page is told nothing of it.)
        expect(dock.got).toEqual([]);
    });
    it("a page of this origin in a slot of the dock (the sign-in page): its window is not this frame's parent, and its origin is not the dock's", async () => {
        const slot = aWindow();
        erase(MINE, slot.window, 53);
        expect((await answerTo(slot, 53)).message.payload).toEqual(refused(53));
        expect(await kept()).toEqual([1, 1, 1]);
    });
    it("the dock's top page on a channel that is not its own (an app's page's channel it carries; its channel to an app's plugin)", async () => {
        erase(DOCK, dock.window, 54, "ex:1:main");
        erase(DOCK, dock.window, 55, "dock/ex");
        expect([(await answerTo(dock, 54)).message.payload, (await answerTo(dock, 55)).message.payload]).toEqual([refused(54), refused(55)]);
        expect(await kept()).toEqual([1, 1, 1]);
    });
});
