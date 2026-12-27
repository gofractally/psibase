// A PAGE ON NO HOST (its host could not be made: frame.ts `couldNotStart`), AND WHAT THE FRAME DOES AROUND IT.
//
// 1. TWO TABS, EACH WITH SUCH A PAGE, DO NOT SET EACH OTHER OFF. A page on no host is entered again whenever its
//    frame reads again who is in front (frame.ts `changed`), and a `storage` event is such a reading. If anything
//    the frame does on that path WROTE a record another tab's frame listens to, two such tabs would make hosts in
//    turn without end. Nothing on the path writes: who is entered is read (./session-reader.ts, read-only, held by
//    its own tests; ./entered-as.ts), the hello reads the floor record and a guest's token (`greeting`), and a host
//    that cannot be made is forgotten (./host-set.ts). Staged here with two frames of one origin on one store: after
//    ONE change of the store each frame tries ONE making more, the store is written by nobody, and it ends there.
// 2. THE WINDOW COMES TO THE FRONT (frame.ts `visibilitychange`): a page on no host is nobody's (./host-set.ts
//    `onePageEach`), so the hosts the other pages are on are told all the same.
//
// The frames are real, with their real set of hosts and their real link to a host (./remote.ts); the hosts are
// stand-ins that record. THE STORE is this document's own, watched: every write that changes it is counted and told
// to EVERY frame here, the writer's too, later, one frame after the other. That is MORE than a browser tells (it
// tells every OTHER document of the origin), so whatever is bounded here is bounded there.
// (One after the other, and the two pages opened one after the other: two frames that load the host's code in the
// same moment are not both given this file's stand-ins by the test runner.)
import { CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import type { Channel } from "./host";
import { fakeIndexedDb } from "./idb-fake";

const hosts = vi.hoisted(() => ({
    /** Each making of a host tried, by any frame: the account it was for. */
    tried: [] as string[],
    /** While true: no host can be made. */
    failing: true,
    sessions: 0,
    /** Each time a host was told that a page's window came to the front: the page's app. */
    fronts: [] as string[],
}));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: object) => given }));
// (The frame's link to a host is the real one. A host that cannot be made, while a test says so: the frame's own making of it fails.)
vi.mock("./remote", async (original) => {
    const real = await original<typeof import("./remote")>();
    return {
        ...real,
        remoteHost: (...given: Parameters<typeof real.remoteHost>) => {
            hosts.tried.push((given[1] as { user: string }).user);
            if (hosts.failing) throw new Error("no room");
            return real.remoteHost(...given);
        },
    };
});
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        as: string;
        session = ++hosts.sessions * 1000;
        constructor(deps: { user: string }) {
            this.as = deps.user;
        }
        /** A page is entered here: it is told this host's state, with its session. */
        attach(channel: Channel) {
            channel.send({ kind: "state", state: { status: "live", reason: "", user: this.as, service: channel.app, session: this.session } } as never);
        }
        detach() {}
        pageFront(channel: Channel) {
            hosts.fronts.push(channel.app);
        }
        notBelow() {}
        settled() {
            return Promise.resolve();
        }
        end() {}
    },
}));
// WHO IS ENTERED: this device's record says alice for every app, and the sealed record cannot be read here.
vi.mock("../sign-in/device", async (original) => ({ ...(await original<typeof import("../sign-in/device")>()), accountFor: () => "alice" }));
vi.mock("./session-reader", () => ({ readSession: async () => ({ ok: false, why: "not read in this test" }) }));

const NETWORK = "net.example:8443";
/** The device's record of accounts: one of the names every frame listens to (frame.ts `DEVICE_RECORD`). */
const DEVICE_RECORD = "psibase.accounts.v1";
const COULD_NOT_START = "not live: the host could not start: no room";
const turns = async (n: number) => {
    for (let i = 0; i < n; ++i) await new Promise((r) => setTimeout(r, 0));
};

// ---- THE STORE, WATCHED ----
/** The name of every record of this origin's store that was written, removed or emptied (null) since the file began, in order. */
const writes: (string | null)[] = [];
let telling = true;
/** The changes of the store that the frames are still to be told of, and whether one is being told now. */
const untold: (string | null)[] = [];
let tellingNow = false;
/** A change of the store: counted, and every frame here is told later (a `storage` event, handed to each frame's own listener in turn). */
const wrote = (key: string | null) => {
    writes.push(key);
    untold.push(key);
    if (tellingNow) return;
    tellingNow = true;
    void (async () => {
        while (untold.length) {
            const next = untold.shift()!;
            for (const one of [...tabs]) {
                await turns(4);
                if (!telling) return;
                const event = new Event("storage");
                Object.defineProperty(event, "storageArea", { value: window.localStorage });
                Object.defineProperty(event, "key", { value: next });
                one.hears(event);
            }
        }
        tellingNow = false;
    })();
};

type Posted = { channel?: string; payload?: { kind?: string; state?: { status?: string; reason?: string; session?: number; user?: string } } };
type Tab = { handle(event: MessageEvent): void; hears(event: Event): void; opened: { app: string; window: Window; posted: Posted[] }[] };
let createFrame: () => Tab["handle"];
const tabs: Tab[] = [];
/** A TAB: a frame of its own (another document of the supervisor's origin, on the same store), with the listener it gave its window for the store's changes. */
const tab = (): Tab => {
    const listeners: ((event: Event) => void)[] = [];
    const add = window.addEventListener.bind(window);
    const taken = vi.spyOn(window, "addEventListener").mockImplementation(((type: string, listener: (event: Event) => void, more?: unknown) =>
        type === "storage" ? void listeners.push(listener) : add(type, listener, more as never)) as never);
    const handle = createFrame();
    taken.mockRestore();
    expect(listeners).toHaveLength(1);
    const made: Tab = { handle, hears: listeners[0], opened: [] };
    tabs.push(made);
    return made;
};
/** The tab's page of `app`, at the app's own address, opens its channel to the frame. Returns what the page is posted. */
const opens = (of: Tab, app: string): Posted[] => {
    const posted: Posted[] = [];
    const page = { postMessage: (message: Posted) => void posted.push(message) } as unknown as Window;
    of.opened.push({ app, window: page, posted });
    of.handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel: "c", action: "open" }, origin: `https://${app}.${NETWORK}`, source: page } as unknown as MessageEvent);
    return posted;
};
/** The states a page heard from the `from`th message on, in words. */
const heard = (posted: Posted[], from = 0) =>
    posted
        .slice(from)
        .filter((m) => m.payload?.kind === "state")
        .map((m) => m.payload!.state!)
        .map((state) => (state.status === "stale" ? `not live: ${state.reason}` : `${state.session ? "a host's number" : '"starting"'} as ${state.user}`));
/** ANOTHER DOCUMENT OF THE ORIGIN WRITES THE DEVICE'S RECORD (a sign-in page does), once: through the store, as any write. */
let stamp = 0;
const theStoreChangesOnce = () => window.localStorage.setItem(DEVICE_RECORD, JSON.stringify({ written: ++stamp }));
/** Long enough for a frame to read, try a making, and for whatever it wrote to be told and acted on, several times over. */
const QUIET = 60;

beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    Object.defineProperty(window, "indexedDB", { configurable: true, value: fakeIndexedDb().idb });
    vi.stubGlobal("BroadcastChannel", undefined);
    // (Which store a write is of: this document's `localStorage` as its own methods see it, learnt by one read.)
    const learnt: Storage[] = [];
    const probe = vi.spyOn(Storage.prototype, "getItem").mockImplementation(function (this: Storage) {
        learnt.push(this);
        return null;
    });
    window.localStorage.getItem("which store");
    probe.mockRestore();
    const local = learnt[0];
    const real = { setItem: Storage.prototype.setItem, removeItem: Storage.prototype.removeItem, clear: Storage.prototype.clear };
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(function (this: Storage, key: string, value: string) {
        const before = this.getItem(key);
        real.setItem.call(this, key, value);
        if (this === local && before !== String(value)) wrote(key);
    });
    vi.spyOn(Storage.prototype, "removeItem").mockImplementation(function (this: Storage, key: string) {
        const before = this.getItem(key);
        real.removeItem.call(this, key);
        if (this === local && before !== null) wrote(key);
    });
    vi.spyOn(Storage.prototype, "clear").mockImplementation(function (this: Storage) {
        const had = this.length;
        real.clear.call(this);
        if (this === local && had > 0) wrote(null);
    });
    const { createClientPluginHost } = await import("./frame");
    createFrame = () => createClientPluginHost({ identity: async () => ({ user: "alice", token: "t" }), submit: async () => ({ block: 5, floor: 5 }) } as never, Promise.resolve("c0ffee")).handle;
});
// (Each test's pages are closed when it is over: a frame with no page does nothing at a change of the store or at the front.)
afterEach(async () => {
    for (const one of tabs.splice(0)) for (const page of one.opened) one.handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel: "c", action: "close" }, origin: `https://${page.app}.${NETWORK}`, source: page.window } as unknown as MessageEvent);
    await turns(QUIET);
});
afterAll(() => {
    telling = false;
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

describe("two tabs, each with a page whose host cannot be made", () => {
    it("ONE CHANGE OF THE STORE: each frame tries ONE making more, nobody writes the store, and it ends there; once the hosts can be made, one change puts each page on its host, and that ends there too", async () => {
        hosts.failing = true;
        const [first, second] = [tab(), tab()];
        const pages = [opens(first, "shop")];
        await vi.waitFor(() => expect(heard(pages[0])).toEqual([COULD_NOT_START]));
        pages.push(opens(second, "shop"));
        await vi.waitFor(() => expect(heard(pages[1])).toEqual([COULD_NOT_START]));
        await turns(QUIET);
        // (So far: one making tried by each frame, when its page opened.)
        const from = { tried: hosts.tried.length, writes: writes.length, heard: pages.map((posted) => posted.length) };
        const since = () => ({
            makingsTried: hosts.tried.slice(from.tried),
            theStoreWasWritten: writes.slice(from.writes),
            thePagesHeard: pages.map((posted, i) => heard(posted, from.heard[i])),
        });
        expect(since()).toEqual({ makingsTried: [], theStoreWasWritten: [], thePagesHeard: [[], []] });

        theStoreChangesOnce();
        await vi.waitFor(() => expect(hosts.tried.length - from.tried).toBeGreaterThanOrEqual(2));
        await turns(QUIET);
        const failed = {
            makingsTried: ["alice", "alice"],
            // (The one write is the other document's, made by this test. No frame wrote.)
            theStoreWasWritten: [DEVICE_RECORD],
            thePagesHeard: [
                ['"starting" as alice', COULD_NOT_START],
                ['"starting" as alice', COULD_NOT_START],
            ],
        };
        expect(since()).toEqual(failed);
        // (And much later: nothing more.)
        await turns(QUIET);
        expect(since()).toEqual(failed);

        // THE HOSTS CAN BE MADE NOW.
        hosts.failing = false;
        theStoreChangesOnce();
        await vi.waitFor(() => expect(pages.map((posted) => heard(posted).at(-1))).toEqual(["a host's number as alice", "a host's number as alice"]));
        await turns(QUIET);
        const entered = {
            makingsTried: [...failed.makingsTried, "alice", "alice"],
            theStoreWasWritten: [DEVICE_RECORD, DEVICE_RECORD],
            thePagesHeard: failed.thePagesHeard.map((before) => [...before, '"starting" as alice', "a host's number as alice"]),
        };
        expect(since()).toEqual(entered);

        // A CHANGE WHILE EACH PAGE IS WHERE IT BELONGS: no making, nothing said.
        theStoreChangesOnce();
        await turns(QUIET);
        expect(since()).toEqual({ ...entered, theStoreWasWritten: [DEVICE_RECORD, DEVICE_RECORD, DEVICE_RECORD] });
    });
});

describe("the window comes to the front while a page of the frame is on no host", () => {
    it("the host of a page opened AFTER it is told, once: the page on no host is nobody's and stops nothing", async () => {
        const one = tab();
        // (The first page: its host cannot be made.)
        hosts.failing = true;
        const shop = opens(one, "shop");
        await vi.waitFor(() => expect(heard(shop)).toEqual([COULD_NOT_START]));
        // (The second page, of another app, opened once a host can be made: it is on alice's host. Nothing read the first again.)
        hosts.failing = false;
        const board = opens(one, "board");
        await vi.waitFor(() => expect(heard(board)).toEqual(["a host's number as alice"]));
        expect(heard(shop)).toEqual([COULD_NOT_START]);
        const from = hosts.fronts.length;
        Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "visible" });
        document.dispatchEvent(new Event("visibilitychange"));
        await turns(QUIET);
        expect(hosts.fronts.slice(from)).toEqual(["board"]);
    });
});
