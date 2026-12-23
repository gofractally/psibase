// A CHANGE OF SETTINGS MADE AS ONE ACCOUNT IS NEVER WRITTEN AS THE NEXT ONE IN USE.
//
// The dock writes an account's settings once, 1.5 s after the last change (common-lib settings.ts). The account in
// use can be another by then. The vault's seal and the file's write each NAME THE ACCOUNT THE SETTINGS WERE OPENED
// FOR (Home ui/src/settings-file.ts; the press through carry.ts `intent(..., as)`), and the supervisor's frame
// carries out neither on a channel that is another account's: "nothing was done". The change stays marked unwritten
// on the device and is written when that account is in use again and its settings are read.
//
// Real: the settings (common-lib settings.ts `openSettings`), their seal and file as Home's page gives them
// (Home ui/src/settings-file.ts), the dock's carrier (Home ui/src/carry.ts), the supervisor's frame (./frame.ts) with
// its set of hosts and its link to a host. Stand-ins: the hosts (they record what they are handed), the vault (it
// answers, and records for whom), and OF HOME'S PAGE the few lines that say who is in use and start again for
// another account, each with its place in Home ui/src/main.ts (the page's own module draws a document as it loads
// and cannot be loaded by a test), and the hooks' two lines for the file (hooks-live.ts prepares the dock's queries
// as it loads; that the write hook hands the account on is held in Home's hooks-live.test.ts).
import { type Settings, openSettings } from "@psibase/common-lib";
import { CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { carrier } from "../../../../Home/ui/src/carry";
import type { Receipt } from "../../../../Home/ui/src/hooks";
import { fromHex, settingsFileOf, toHex } from "../../../../Home/ui/src/settings-file";
import type { Channel } from "./host";
import { fakeIndexedDb } from "./idb-fake";

type Seen = { as: string; calls: { app: string; method: string; args: string }[] };
const hosts = vi.hoisted(() => ({
    made: [] as unknown[],
    sessions: 0,
    /** Who this device's record says is entered, for every app. */
    signedIn: "alice",
    /** While set: the frame's NEXT read of who is signed in waits for it (one read, of one page). */
    reading: undefined as Promise<void> | undefined,
}));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: object) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        seen: Seen;
        session = ++hosts.sessions * 1000;
        constructor(deps: { user: string; told?: string }) {
            this.seen = { as: deps.told ?? deps.user, calls: [] };
            hosts.made.push(this.seen);
        }
        attach(channel: Channel) {
            channel.send({ kind: "state", state: { status: "live", reason: "", user: this.seen.as, service: channel.app, session: this.session } } as never);
        }
        detach() {}
        /** The dock's own plugin: there is no settings file yet (`settings_read`: null), and a write is done (`settings_write`: true). */
        call(channel: Channel, id: number, method: string, args: string) {
            this.seen.calls.push({ app: channel.app, method, args });
            channel.send({ kind: "reply", id, ok: true, json: method === "settings_read" ? "null" : "true" } as never);
        }
        live() {}
        notBelow() {}
        settled() {
            return Promise.resolve();
        }
        end() {}
    },
}));
vi.mock("../sign-in/device", async (original) => ({ ...(await original<typeof import("../sign-in/device")>()), accountFor: () => hosts.signedIn }));
vi.mock("./session-reader", () => ({
    readSession: async () => {
        const held = hosts.reading;
        hosts.reading = undefined;
        await held;
        return { ok: false, why: "not read in this test" };
    },
}));

const NETWORK = "net.example:8443";
const DOCK = `https://home.${NETWORK}`;
const made = () => hosts.made as Seen[];
const later = (deliver: () => void) => void setTimeout(deliver, 0);
const turns = async (n: number) => {
    for (let i = 0; i < n; ++i) await new Promise((r) => setTimeout(r, 0));
};
type Posted = { channel?: string; payload?: { kind?: string; id?: number; ok?: boolean; code?: string; message?: string; state?: { status?: string; session?: number; user?: string } } };
const posted: Posted[] = [];
const received: { channel?: string; action?: string; method?: string; id?: number; as?: string; intent?: boolean; args?: string }[] = [];
/** For whom the vault was asked to seal, each time. */
const sealedFor: string[] = [];
let carry: ReturnType<typeof carrier>;
const dockWindow = {
    postMessage: (message: Posted) =>
        later(() => {
            posted.push(message);
            carry?.back(message);
        }),
} as unknown as Window;

// ---- HOME'S PAGE, as much of it as says who is in use (Home ui/src/main.ts) ----
/** Who the node says is signed in (`who`), and who the supervisor's frame said its host runs as (`device`: `onDevice`). */
let who = "alice";
let device: string | undefined;
/** main.ts `carrying`: the supervisor is used only while it is this account's (`apart`: the two differ; desk.ts `parted`). */
const carrying = () => {
    if (device === undefined || device !== who) throw new Error("the supervisor is not this account's yet");
    return carry;
};
/** The dock's hooks' two lines for the file (hooks-live.ts `settingsFile` and `writeSettings`): a question that reads, and a press FOR THE ACCOUNT NAMED, come back as applied or refused in the words it failed with. */
const fileRead = async () => {
    const said = await carry.ask("home", "settings_read");
    return typeof said === "string" ? fromHex(said) : null;
};
const fileWrite = (bytes: Uint8Array, as: string): Promise<Receipt> =>
    carry.intent("home", "settings_write", { bytes: toHex(bytes) }, as).then(
        (): Receipt => ({ state: "applied" }),
        (why: Error): Receipt => ({ state: "refused", refused: why.message }),
    );
/** The timers of the settings' one write (settings.ts `later(..., debounceMs)`, 1.5 s): fired by the test, which is the 1.5 s passing. */
const timers: (() => void)[] = [];
/** The device's copy of each account's settings (main.ts: `localStorage`, a name an account). */
const caches = new Map<string, string>();
type Kept = { appearance: string };
/** main.ts `takeSettings`: the settings of the account in use, their seal and file as THAT account (settings-file.ts). */
const takeSettings = (as: string): Settings<Kept> =>
    openSettings<Kept>({
        account: as,
        app: "home",
        name: "preferences",
        defaults: { appearance: "auto" },
        cache: { read: () => caches.get(as) ?? null, write: (text) => void caches.set(as, text) },
        ...settingsFileOf(as, { carrying, read: fileRead, write: fileWrite, notWritten: () => undefined, written: () => undefined }),
        later: (fn) => (timers.push(fn), fn),
        cancel: (timer) => void (timers.includes(timer as () => void) && timers.splice(timers.indexOf(timer as () => void), 1)),
    });
/** main.ts `start`, for another account: the dock's channels are closed, what the supervisor said is forgotten, the settings are the next account's (the object before is dropped: `settings = undefined`), and the dock's channel to its own plugin is listened to. */
const start = (account: string) => {
    carry.forgetOwn();
    who = account;
    device = undefined;
    carry.listen("home");
    return takeSettings(account);
};
/** The frame learns that the account entered on this device is another (the device's record changed: a `storage` event), and moves its pages. */
const theDeviceSays = (account: string) => {
    hosts.signedIn = account;
    const event = new Event("storage");
    Object.defineProperty(event, "storageArea", { value: window.localStorage });
    Object.defineProperty(event, "key", { value: null });
    window.dispatchEvent(event);
};
const stateOf = (channel: string) => posted.filter((m) => m.channel === channel && m.payload?.kind === "state").at(-1)?.payload?.state?.user;
/** THE ACCOUNT IN USE BECOMES `account`: the supervisor's frame first (its pages move), then the dock starts again as it; resolved once the frame says it runs as it. Returns that account's settings, opened from the device's copy. */
const inUse = async (account: string) => {
    theDeviceSays(account);
    await vi.waitFor(() => expect(stateOf("dock/home")).toBe(account));
    await turns(10);
    const settings = start(account);
    await vi.waitFor(() => expect(device).toBe(account));
    return settings;
};

/** A read of the frame's that a test holds is let go when the test is over, whatever became of it. */
const holds: (() => void)[] = [];
afterEach(async () => {
    holds.splice(0).forEach((letGo) => letGo());
    hosts.reading = undefined;
    await turns(20);
});

beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    Object.defineProperty(window, "parent", { configurable: true, value: dockWindow });
    Object.defineProperty(window, "top", { configurable: true, value: dockWindow });
    Object.defineProperty(window, "indexedDB", { configurable: true, value: fakeIndexedDb().idb });
    vi.stubGlobal("BroadcastChannel", undefined);
    const { createClientPluginHost } = await import("./frame");
    const frame = createClientPluginHost(
        {
            identity: async (_origin: string, user: string) => ({ user, token: "t" }),
            submit: async () => ({ block: 5, floor: 5 }),
            // THE VAULT: it seals for the account the frame names, and says so in what it gives back.
            seal: async (op: string, account: string, _app: string, _name: string, data: string) => {
                sealedFor.push(account);
                return op === "ks/seal" ? { ok: true, value: { sealed: toHex(new TextEncoder().encode(`sealed for ${account}: `)) + data } } : { ok: true, value: { data } };
            },
            // (The chain, for a role: the person's own sign-in service; and the account `team`, whose own service is `guild` and says the person may approve.)
            rolesAuthOf: async () => "auth-sig",
            rolesLevel: async () => ({ service: "guild", level: "approve" }),
        } as never,
        Promise.resolve("c0ffee"),
    ).handle;
    carry = carrier({
        parted: () => false,
        unpublished: () => undefined,
        post: (message) => {
            expect(isClientPluginRequest(message)).toBe(true);
            expect((message as { type?: unknown }).type).toBe(CLIENT_PLUGIN_REQUEST);
            later(() => {
                received.push(message as (typeof received)[number]);
                frame({ data: message, origin: DOCK, source: dockWindow } as unknown as MessageEvent);
            });
        },
        tell: () => undefined,
        who: () => who,
        present: () => undefined,
        dismiss: () => undefined,
        serves: () => true,
        asks: () => true,
        // (main.ts `onDevice`.)
        device: (user: string) => void (device = user),
        // (`team` is a role the dock itself entered.)
        onStack: (account: string) => account === "team",
    } as Parameters<typeof carrier>[0]);
    // (The dock's own channel is open from the page's start: main.ts asks who the supervisor is entered as.)
    carry.askDevice();
});
afterAll(() => vi.unstubAllGlobals());

/** Each write of the settings file a host carried out: whose host, and what it was handed (for whom it was sealed, and the settings in it). */
const carriedOut = () =>
    made().flatMap((h) => h.calls.filter((c) => c.method === "settings_write").map((c) => `by the host of ${h.as}: ${new TextDecoder().decode(fromHex((JSON.parse(c.args) as { bytes: string }).bytes)).replace(/\{.*"values":/, "").replace(/\}$/, "")}`));
const mark = () => ({ received: received.length, posted: posted.length, written: carriedOut().length, sealed: sealedFor.length });
/** What the frame was asked and answered about a seal and about a write of the settings file, and what was carried out, since `from`. */
const facts = (from: ReturnType<typeof mark>) => {
    const answerOf = (kind: string, id: number | undefined, done: string) => {
        const reply = posted.slice(from.posted).find((p) => p.payload?.kind === kind && p.payload.id === id)?.payload;
        return reply ? (reply.ok ? done : `${reply.code}: ${reply.message}`) : "nothing";
    };
    const seals = received.slice(from.received).filter((m) => m.action === "seal");
    const writes = received.slice(from.received).filter((m) => m.action === "call" && m.method === "settings_write");
    return {
        theVaultWasAskedToSealAs: seals.map((m) => m.as),
        theFrameAnsweredTheSeal: seals.map((m) => answerOf("seal", m.id, "sealed")),
        theVaultSealedFor: sealedFor.slice(from.sealed),
        theWritesTheFrameReceived: writes.map((m) => `on ${m.channel}, ${m.as === undefined ? "unnamed" : `as ${m.as}`}${m.intent ? ", a press" : ""}`),
        theFrameAnsweredTheWrite: writes.map((m) => answerOf("reply", m.id, "carried out")),
        theWritesCarriedOut: carriedOut().slice(from.written),
    };
};
/** THE 1.5 s ARE OVER: every write that waits is made. */
const theWaitIsOver = async () => {
    timers.splice(0).forEach((fire) => fire());
    await turns(30);
};

describe("a change of settings made as one account, and the account in use is another before the 1.5 s are over", () => {
    it("THE ORDER HOME'S PAGE HAS (the supervisor's record changes, the node follows, the dock starts again): the write is still made by the timer, as alice, and stops at its first step; her change stays unwritten", async () => {
        carry.listen("home");
        const alices = takeSettings("alice");
        await vi.waitFor(() => expect(device).toBe("alice"));
        expect(await alices.load()).toBe(true);
        const from = mark();
        // ALICE CHANGES A SETTING: kept on the device at once, and one write waits for the 1.5 s.
        alices.set({ appearance: "dark" });
        expect({ timers: timers.length, unwritten: alices.unwritten }).toEqual({ timers: 1, unwritten: true });
        // THE ACCOUNT IN USE BECOMES BOB.
        const bobs = await inUse("bob");
        expect(await bobs.load()).toBe(true);
        // (Nothing cancelled alice's timer: her settings were dropped, and they have no way to be told.)
        expect(timers.length).toBe(1);
        await theWaitIsOver();
        // The vault is asked to seal AS ALICE, on the dock's own channel, which is bob's by now: the frame refuses,
        // the vault is asked nothing, and no write is sent.
        expect({ ...facts(from), alicesChangeIsStillUnwritten: alices.unwritten }).toEqual({
            theVaultWasAskedToSealAs: ["alice"],
            theFrameAnsweredTheSeal: ["another-account: this page is not signed in as that account"],
            theVaultSealedFor: [],
            theWritesTheFrameReceived: [],
            theFrameAnsweredTheWrite: [],
            theWritesCarriedOut: [],
            alicesChangeIsStillUnwritten: true,
        });
    });

    it("AFTERWARDS, ALICE IS IN USE AGAIN and her settings are opened and read: the change that was left unwritten is written then, sealed for alice and carried out by alice's host", async () => {
        const from = mark();
        const alices = await inUse("alice");
        // (Opened from the device's copy: the change is there, and marked unwritten.)
        expect({ appearance: alices.get().appearance, unwritten: alices.unwritten }).toEqual({ appearance: "dark", unwritten: true });
        // (No timer waits for it: it is the reading of the file that writes it. main.ts `syncSettings`.)
        expect(timers.length).toBe(0);
        expect(await alices.load()).toBe(true);
        expect({ ...facts(from), alicesChangeIsStillUnwritten: alices.unwritten }).toEqual({
            theVaultWasAskedToSealAs: ["alice"],
            theFrameAnsweredTheSeal: ["sealed"],
            theVaultSealedFor: ["alice"],
            theWritesTheFrameReceived: ["on dock/home, as alice, a press"],
            theFrameAnsweredTheWrite: ["carried out"],
            theWritesCarriedOut: ['by the host of alice: sealed for alice: {"appearance":"dark"}'],
            alicesChangeIsStillUnwritten: false,
        });
    });

    it("THE MOMENT HELD OPEN (the frame has moved the dock's channel to its plugin to the next account's host, and not yet its own channel): the seal as alice is answered, the write names alice, the frame refuses it on bob's channel, no host carries it out, and alice's change stays unwritten", async () => {
        const alices = await inUse("alice");
        await alices.load();
        timers.splice(0);
        const from = mark();
        alices.set({ appearance: "light" });
        expect(timers.length).toBe(1);
        // The frame's first read after the change (its own channel's page, opened first) is held; the others go on.
        hosts.reading = new Promise<void>((letGo) => holds.push(letGo));
        const bobs = await inUse("bob");
        await bobs.load();
        expect(stateOf("dock")).toBe("alice");
        await theWaitIsOver();
        expect({ ...facts(from), alicesChangeIsStillUnwritten: alices.unwritten, theFramesOwnChannelIs: stateOf("dock"), theDocksChannelToItsPluginIs: stateOf("dock/home") }).toEqual({
            theVaultWasAskedToSealAs: ["alice"],
            theFrameAnsweredTheSeal: ["sealed"],
            theVaultSealedFor: ["alice"],
            theWritesTheFrameReceived: ["on dock/home, as alice, a press"],
            theFrameAnsweredTheWrite: ["another-account: this app is entered as bob, not as alice: nothing was done"],
            theWritesCarriedOut: [],
            alicesChangeIsStillUnwritten: true,
            theFramesOwnChannelIs: "alice",
            theDocksChannelToItsPluginIs: "bob",
        });
    });

    it("A ROLE DOES NOT OPEN THIS: a change made as the person, and a role entered before the 1.5 s are over, is sealed and written as the person, by the person's host", async () => {
        const alices = await inUse("alice");
        await alices.load();
        timers.splice(0);
        // (The dock's channel to an app's plugin, to see by it that the role is in use.)
        carry.listen("shop");
        await vi.waitFor(() => expect(stateOf("dock/shop")).toBe("alice"));
        const from = mark();
        alices.set({ appearance: "sepia" });
        expect(timers.length).toBe(1);
        // THE PERSON ENTERS A ROLE: the dock says so on its own channel, and the frame moves the apps' channels to the role's host.
        await carry.roles("roles-use", "alice", { account: "team", stack: ["team"] });
        await vi.waitFor(() => expect(stateOf("dock/shop")).toBe("team"));
        await theWaitIsOver();
        expect({ ...facts(from), thePersonsChangeIsStillUnwritten: alices.unwritten, theDocksChannelToAnAppsPluginIs: stateOf("dock/shop"), theDocksChannelToItsOwnPluginIs: stateOf("dock/home"), theFramesOwnChannelIs: stateOf("dock") }).toEqual({
            theVaultWasAskedToSealAs: ["alice"],
            theFrameAnsweredTheSeal: ["sealed"],
            theVaultSealedFor: ["alice"],
            theWritesTheFrameReceived: ["on dock/home, as alice, a press"],
            theFrameAnsweredTheWrite: ["carried out"],
            theWritesCarriedOut: ['by the host of alice: sealed for alice: {"appearance":"sepia"}'],
            thePersonsChangeIsStillUnwritten: false,
            theDocksChannelToAnAppsPluginIs: "team",
            theDocksChannelToItsOwnPluginIs: "alice",
            theFramesOwnChannelIs: "alice",
        });
        await carry.roles("roles-use", "alice", {});
    });
});
