// SENDING IN THE BACKGROUND AT THE SUPERVISOR'S FRAME (frame.ts; ../../../BACKGROUND-SEND.md): which channels the
// frame says are a page of their app; the check it makes itself, where the key is reached, for a transaction no page
// asked for (the switch read from this origin's own record; signed only through a channel it made as a page); and
// the dock's four actions on the switches, as they reach this frame.
// (The host here is a stand-in that records; the host itself: host-background.test.ts. IndexedDB is ./idb-fake.ts.)
import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

import { isDockBackgroundRequest } from "./background-dock";
import { idbBackground } from "./background-store";
import type { Channel, SubmitRequest } from "./host";
import { fakeIndexedDb } from "./idb-fake";

type Seen = { deps: { submit(request: SubmitRequest): Promise<unknown>; user: string }; attached: Channel[]; answered: [Channel, number, string][] };
const hosts = vi.hoisted(() => ({ made: [] as unknown[] }));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        seen: Seen;
        constructor(deps: Seen["deps"]) {
            this.seen = { deps, attached: [], answered: [] };
            hosts.made.push(this.seen);
        }
        attach(channel: Channel) {
            this.seen.attached.push(channel);
        }
        detach() {}
        backgroundAnswered(channel: Channel, ask: number, answer: string) {
            this.seen.answered.push([channel, ask, answer]);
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
const CHAIN = "c0ffee";
const DOCK = `https://home.${NETWORK}`;
const WORDS = "cancel order 7 at its time";
const REASON = "Cancel your orders when they expire";
const made = () => hosts.made as Seen[];
const channels = () => made().flatMap((h) => h.attached);

/** A window as the frame sees it: what was posted to it. */
const aWindow = () => {
    const got: { message: any; to: string }[] = [];
    return { got, window: { postMessage: (message: unknown, to: string) => void got.push({ message, to }) } as unknown as Window };
};
/** THE DOCK'S TOP PAGE: this frame's parent, and the top window. */
const dock = aWindow();
const idb = fakeIndexedDb();
/** The switches as another context of this origin writes them (the host in its worker; the dock's frame). */
const switches = idbBackground(idb.idb, () => undefined);
const submits: { origin: string; user: string; transaction: Record<string, unknown> }[] = [];

/** A page's `/host.html` frame serves the pages of ONE origin: here, one frame for each origin that speaks. */
let frameOf: (origin: string) => (event: MessageEvent) => void;
beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    // (This document's origin, as a browser has it; its parent and top; its IndexedDB.)
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    Object.defineProperty(window, "parent", { configurable: true, value: dock.window });
    Object.defineProperty(window, "top", { configurable: true, value: dock.window });
    Object.defineProperty(window, "indexedDB", { configurable: true, value: idb.idb });
    // (No other context is told here: a channel that is opened is not left open by a test.)
    vi.stubGlobal("BroadcastChannel", undefined);
    const { createClientPluginHost } = await import("./frame");
    const frames = new Map<string, (event: MessageEvent) => void>();
    frameOf = (origin) => {
        if (!frames.has(origin))
            frames.set(
                origin,
                createClientPluginHost(
                    {
                        identity: async () => ({ user: "alice", token: "t" }),
                        submit: async (from: string, user: string, transaction: unknown) => (submits.push({ origin: from, user, transaction: transaction as Record<string, unknown> }), { block: 5, floor: 5 }),
                        // (The chain, for a role: alice's own sign-in service, and the account `team`, whose own is `guild` and says alice may approve.)
                        rolesAuthOf: async () => "auth-sig",
                        rolesLevel: async () => ({ service: "guild", level: "approve" }),
                    } as never,
                    Promise.resolve(CHAIN),
                ).handle,
            );
        return frames.get(origin)!;
    };
});
afterAll(() => vi.unstubAllGlobals());

/** A message of the page library's from the page at `origin`, in the window `source`. */
const say = (origin: string, source: Window, data: object) => {
    const message = { type: CLIENT_PLUGIN_REQUEST, ...data };
    expect(isClientPluginRequest(message) || isDockBackgroundRequest(message)).toBe(true);
    frameOf(origin)({ data: message, origin, source } as unknown as MessageEvent);
};
/** The channel the host was given for a page that opened `name`, once it is attached. */
const opened = async (origin: string, source: Window, name: string, more: object = {}) => {
    const before = new Set(channels());
    say(origin, source, { channel: name, action: "open", ...more });
    return vi.waitFor(() => {
        const fresh = channels().filter((c) => !before.has(c));
        expect(fresh).toHaveLength(1);
        return fresh[0];
    });
};
/** The dock's answer to its message `id` on `channel`, when it has come. */
const answerTo = (channel: string, id: number, nth = 1) =>
    vi.waitFor(() => {
        const found = dock.got.filter((g) => g.message.type === CLIENT_PLUGIN_MESSAGE && g.message.channel === channel && g.message.id === id);
        expect(found.length).toBeGreaterThanOrEqual(nth);
        expect(found[nth - 1].to).toBe(DOCK);
        return found[nth - 1].message.payload as { kind: string; id: number; ok: boolean; why?: string; apps?: { app: string; on: boolean; reason: string }[] };
    });
/** The host of the channel, as the frame made it (the one whose pages include it). */
const hostOf = (channel: Channel) => made().find((h) => h.attached.includes(channel))!;
const background = (channel: Channel, more: Partial<SubmitRequest> = {}): SubmitRequest => ({
    actions: [{ service: "ex", method: "cancel", data: new Uint8Array([1, 2, 3]) }],
    confirm: false,
    app: "ex",
    origin: "ex",
    under: "ex",
    fuel: 0,
    background: { words: WORDS },
    channel,
    ...more,
});

describe("WHICH CHANNELS ARE A PAGE OF THEIR APP (the frame's word, from the origin that opened them)", () => {
    it("an app's page at its own address; under the dock, a page of an app the dock carries. Not the dock's own channel to an app's plugin, not the terminal page there, not the network's terminal page", async () => {
        const ex = aWindow();
        const own = await opened(`https://ex.${NETWORK}`, ex.window, "c");
        expect([own.app, own.shell, own.page]).toEqual(["ex", undefined, true]);
        // (Whatever an app's page at its own address names its channel, it is that app's page.)
        const named = await opened(`https://chat.${NETWORK}`, aWindow().window, "dock/ex");
        expect([named.app, named.shell, named.page]).toEqual(["chat", undefined, true]);
        const carried = await opened(DOCK, dock.window, "ex:1:main", { view: "ex" });
        expect([carried.app, carried.shell, carried.page]).toEqual(["ex", "home", true]);
        const plugin = await opened(DOCK, dock.window, "dock/ex", { view: "ex" });
        expect([plugin.app, plugin.shell, plugin.page]).toEqual(["ex", "home", undefined]);
        const terminal = await opened(DOCK, dock.window, "ex:2:terminal", { view: "ex", terminal: true });
        expect([terminal.app, terminal.shell, terminal.terminal, terminal.page]).toEqual(["ex", "home", true, undefined]);
        const cli = await opened(`https://cli.${NETWORK}`, aWindow().window, "t", { view: "ex" });
        expect([cli.app, cli.shell, cli.page]).toEqual(["ex", "cli", undefined]);
    });
});

describe("THE FRAME'S OWN CHECK of a transaction sent in the background, where the key is reached", () => {
    it("signed through a page of the app, with the switch on in THIS origin's record: handed to the key store with its mark", async () => {
        const page = await opened(DOCK, dock.window, "ex:3:main", { view: "ex" });
        await switches.set(CHAIN, "alice", "ex", true, REASON);
        const before = submits.length;
        await hostOf(page).deps.submit(background(page));
        expect(submits).toHaveLength(before + 1);
        expect(submits.at(-1)!.user).toBe("alice");
        expect(submits.at(-1)!.transaction).toMatchObject({ under: "ex", confirm: false, opener: "ex", view: "ex", background: { words: WORDS } });
    });

    it("REFUSED: the switch is off in this origin's record, whatever the host found; and it is read at each one", async () => {
        const page = await opened(DOCK, dock.window, "ex:4:main", { view: "ex" });
        const before = submits.length;
        await switches.set(CHAIN, "alice", "ex", false);
        await expect(hostOf(page).deps.submit(background(page))).rejects.toThrow('host: "May send in the background" is not switched on for ex as alice on this device');
        // Another account's switch, and another network's, are not this person's.
        await switches.set(CHAIN, "bob", "ex", true, REASON);
        await switches.set("another-chain", "alice", "ex", true, REASON);
        await expect(hostOf(page).deps.submit(background(page))).rejects.toThrow(/is not switched on for ex as alice/);
        expect(submits).toHaveLength(before);
        await switches.set(CHAIN, "alice", "ex", true);
        await hostOf(page).deps.submit(background(page));
        expect(submits).toHaveLength(before + 1);
    });

    it("REFUSED: through a channel this frame did not make as a page of the app (the dock's own channel to the app's plugin), though the switch is on", async () => {
        const plugin = await opened(DOCK, dock.window, "dock/chat", { view: "chat" });
        await switches.set(CHAIN, "alice", "chat", true, REASON);
        const before = submits.length;
        const chat = { app: "chat", origin: "chat", under: "chat", actions: [{ service: "chat", method: "send", data: new Uint8Array([1]) }] };
        await expect(hostOf(plugin).deps.submit(background(plugin, chat))).rejects.toThrow("host: no page asked for this transaction: no page of chat is open");
        expect(submits).toHaveLength(before);
        // The same transaction through a page of chat is signed.
        const page = await opened(DOCK, dock.window, "chat:1:main", { view: "chat" });
        await hostOf(page).deps.submit(background(page, chat));
        expect(submits).toHaveLength(before + 1);
    });

    it("REFUSED WHILE A ROLE IS IN USE, also through a page that is still the person's (the role's own sign-in service's)", async () => {
        const page = await opened(DOCK, dock.window, "guild:1:main", { view: "guild" });
        const guild = { app: "guild", origin: "guild", under: "guild", actions: [{ service: "guild", method: "tally", data: new Uint8Array([1]) }] };
        await switches.set(CHAIN, "alice", "guild", true, REASON);
        const before = submits.length;
        await hostOf(page).deps.submit(background(page, guild));
        expect(submits).toHaveLength(before + 1);
        // The dock says a role is in use, on its own channel.
        await opened(DOCK, dock.window, "dock");
        const roles = (id: number) => vi.waitFor(() => expect(dock.got.find((g) => g.message.payload?.kind === "roles" && g.message.payload.id === id)?.message.payload.ok).toBe(true));
        say(DOCK, dock.window, { channel: "dock", action: "roles-use", id: 800, as: "alice", account: "team", stack: ["team"] });
        await roles(800);
        try {
            await expect(hostOf(page).deps.submit(background(page, guild))).rejects.toThrow("host: no page asked for this transaction: nothing is sent in the background while a role is in use");
            expect(submits).toHaveLength(before + 1);
        } finally {
            say(DOCK, dock.window, { channel: "dock", action: "roles-use", id: 801, as: "alice" });
            await roles(801);
        }
        await hostOf(page).deps.submit(background(page, guild));
        expect(submits).toHaveLength(before + 2);
    });

    it("a page's own transaction through that channel is as it was: no mark, no switch read", async () => {
        const page = await opened(DOCK, dock.window, "notes:1:main", { view: "notes" });
        const before = submits.length;
        await hostOf(page).deps.submit({ actions: [{ service: "notes", method: "save", data: new Uint8Array([1]) }], confirm: false, app: "notes", origin: "notes", under: undefined, fuel: 0, channel: page });
        expect(submits).toHaveLength(before + 1);
        expect("background" in submits.at(-1)!.transaction).toBe(false);
    });
});

describe("THE DOCK'S ACTIONS on the switches, at this frame", () => {
    it("the list is answered to the dock's top page on its own channel, in the envelope its calls are answered in; an app's page is refused", async () => {
        await switches.set(CHAIN, "alice", "ex", true, REASON);
        say(DOCK, dock.window, { channel: "dock", action: "background-list", id: 900 });
        const listed = await answerTo("dock", 900);
        expect(listed.ok).toBe(true);
        expect(listed.apps!.filter((r) => r.app === "ex").map((r) => [r.on, r.reason])).toEqual([[true, REASON]]);
        // An app's page, in its own window, on a channel it names `dock`.
        const ex = aWindow();
        say(`https://ex.${NETWORK}`, ex.window, { channel: "dock", action: "background-list", id: 901 });
        await vi.waitFor(() => expect(ex.got).toHaveLength(1));
        expect(ex.got[0].message.payload).toEqual({ kind: "reply", id: 901, ok: false, why: "not-the-dock" });
        expect(ex.got[0].to).toBe(`https://ex.${NETWORK}`);
    });

    it("LIVE: the dock's own turn of a switch comes back as the list again, with the id of the list", async () => {
        await switches.set(CHAIN, "alice", "ex", true, REASON);
        say(DOCK, dock.window, { channel: "dock", action: "background-list", id: 910, live: true });
        await answerTo("dock", 910);
        say(DOCK, dock.window, { channel: "dock", action: "background-set", id: 911, app: "ex", on: false });
        expect(await answerTo("dock", 911)).toEqual({ kind: "reply", id: 911, ok: true });
        const again = await answerTo("dock", 910, 2);
        expect(again.apps!.filter((r) => r.app === "ex").map((r) => r.on)).toEqual([false]);
        expect((await switches.get(CHAIN, "alice", "ex"))?.on).toBe(false);
        say(DOCK, dock.window, { channel: "dock", action: "background-unwatch", id: 910 });
        await answerTo("dock", 910, 3);
    });

    it("an answer goes to the host of the page it names, for that page's channel: a page of an app that the dock's own window opened, and no other channel", async () => {
        const page = await opened(DOCK, dock.window, "ex:5:main", { view: "ex" });
        await opened(DOCK, dock.window, "dock/notes", { view: "notes" });
        say(DOCK, dock.window, { channel: "ex:5:main", action: "background-answer", id: 920, ask: 4, answer: "allow", shown_ms: 1500 });
        expect(await answerTo("ex:5:main", 920)).toEqual({ kind: "reply", id: 920, ok: true });
        await vi.waitFor(() => expect(hostOf(page).answered).toEqual([[page, 4, "allow"]]));
        // The dock's own channel to an app's plugin, and a channel nobody opened: no page.
        say(DOCK, dock.window, { channel: "dock/notes", action: "background-answer", id: 921, ask: 4, answer: "allow", shown_ms: 1500 });
        expect(await answerTo("dock/notes", 921)).toEqual({ kind: "reply", id: 921, ok: false, why: "not-a-page" });
        say(DOCK, dock.window, { channel: "ex:9:none", action: "background-answer", id: 922, ask: 4, answer: "allow", shown_ms: 1500 });
        expect(await answerTo("ex:9:none", 922)).toEqual({ kind: "reply", id: 922, ok: false, why: "not-a-page" });
        // A page of ex at its own address names the dock's channel: it is not the dock.
        const ex = aWindow();
        say(`https://ex.${NETWORK}`, ex.window, { channel: "ex:5:main", action: "background-answer", id: 923, ask: 4, answer: "allow", shown_ms: 1500 });
        await vi.waitFor(() => expect(ex.got).toHaveLength(1));
        expect(ex.got[0].message.payload).toEqual({ kind: "reply", id: 923, ok: false, why: "not-the-dock" });
        expect(made().flatMap((h) => h.answered)).toEqual([[page, 4, "allow"]]);
    });
});
