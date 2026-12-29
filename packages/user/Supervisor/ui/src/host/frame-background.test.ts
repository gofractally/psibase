// SENDING IN THE BACKGROUND AT THE SUPERVISOR'S FRAME (frame.ts; ../../../BACKGROUND-SEND.md): which channels the
// frame says are a page of their app; the check it makes itself, where the key is reached, for a transaction no page
// asked for (the switch read from this origin's own record; signed only through a channel it made as a page that the
// dock's top page opened); the dock's four actions on the switches, as they reach this frame; and who is posted the
// host's word that an app sent a transaction in the background (the dock's top page, and no other window).
// (The host here is a stand-in that records; the host itself: host-background.test.ts. IndexedDB is ./idb-fake.ts.)
import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { isDockBackgroundRequest } from "./background-dock";
import { idbBackground } from "./background-store";
import type { Channel, SubmitRequest } from "./host";
import { fakeIndexedDb } from "./idb-fake";
import { NO_ARGUMENTS, accountNumber, actionsOf, packTransaction, packTransfer } from "./transaction";

type Seen = { deps: { submit(request: SubmitRequest): Promise<unknown>; user: string }; attached: Channel[]; answered: [Channel, number, string][] };
const hosts = vi.hoisted(() => ({ made: [] as unknown[] }));
/** Who this device's record says is entered, for every app. A test that changes it puts it back. */
const who = vi.hoisted(() => ({ account: "alice" }));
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
vi.mock("../sign-in/device", async (original) => ({ ...(await original<typeof import("../sign-in/device")>()), accountFor: () => who.account }));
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
const submits: { origin: string; user: string; transaction: Record<string, unknown>; told?: unknown; checked?: unknown }[] = [];
/** What the key store's side fails its next transactions with, in turn. None: it signs and sends, and the node applies. */
const keyStoreFails: unknown[] = [];
/** What the key store's side says the transaction's actions answered, where a test has it say so. */
const keyStoreSays: { answers?: Uint8Array[] } = {};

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
                        submit: async (from: string, user: string, transaction: unknown, told: unknown, checked: unknown) => {
                            if (keyStoreFails.length > 0) throw keyStoreFails.shift();
                            submits.push({ origin: from, user, transaction: transaction as Record<string, unknown>, told, checked });
                            return { block: 5, floor: 5, ...(keyStoreSays.answers ? { answers: keyStoreSays.answers } : {}) };
                        },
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
    it("an app's page at its own address; under the dock, a page of an app the dock carries. Not the dock's own channel to an app's plugin", async () => {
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
    });

    it("REFUSED WHOLE, no channel: an `open` that says `terminal`, true or false, from the dock's origin and from an app's", async () => {
        const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
        try {
            const ex = aWindow();
            say(DOCK, dock.window, { channel: "ex:2:terminal", action: "open", view: "ex", terminal: true });
            say(DOCK, dock.window, { channel: "ex:2:not", action: "open", view: "ex", terminal: false });
            say(`https://ex.${NETWORK}`, ex.window, { channel: "t", action: "open", terminal: true });
            expect(said.mock.calls.map((c) => c[0])).toEqual([
                "client host: a page of home opened a channel marked as a terminal's: refused (no channel is marked so)",
                "client host: a page of home opened a channel marked as a terminal's: refused (no channel is marked so)",
                "client host: a page of ex opened a channel marked as a terminal's: refused (no channel is marked so)",
            ]);
            // (What each window opens next is the ONE channel made since, which `opened` holds on its own line:
            // nothing was kept for the ones refused.)
            const carried = await opened(DOCK, dock.window, "chat:2:main", { view: "chat" });
            expect([carried.app, carried.shell, carried.page]).toEqual(["chat", "home", true]);
            const own = await opened(`https://ex.${NETWORK}`, ex.window, "c2");
            expect([own.app, own.shell, own.page]).toEqual(["ex", undefined, true]);
        } finally {
            said.mockRestore();
        }
    });

    it("the reserved name `cli` is an origin like any other: its page that names a view opens nothing, and one that names none is a page of its own app", async () => {
        const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
        try {
            const held = aWindow();
            say(`https://cli.${NETWORK}`, held.window, { channel: "t", action: "open", view: "ex" });
            expect(said.mock.calls.map((c) => c[0])).toEqual(["client host: a page of cli named the app it is a view of: refused (only the dock does)"]);
            // (The ONE channel made since, by `opened`'s own line: nothing was opened for the one refused.)
            const own = await opened(`https://cli.${NETWORK}`, held.window, "c");
            expect([own.app, own.shell, own.page]).toEqual(["cli", undefined, true]);
        } finally {
            said.mockRestore();
        }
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
        await expect(hostOf(page).deps.submit(background(page))).rejects.toThrow('host: "Background transactions" is not switched on for ex as alice on this device');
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

    it("REFUSED WHERE THE PERSON COULD NOT BE TOLD, though the switch is on: through the app's page at its own address; and through a page that a window of the dock's origin opened which is not this frame's parent at the top", async () => {
        const NOT_TOLD = "host: no page asked for this transaction: no page of ex is open in Home, where the person is told of each transaction sent in the background";
        await switches.set(CHAIN, "alice", "ex", true, REASON);
        const before = submits.length;
        const own = await opened(`https://ex.${NETWORK}`, aWindow().window, "own:1");
        expect([own.app, own.shell, own.page]).toEqual(["ex", undefined, true]);
        await expect(hostOf(own).deps.submit(background(own))).rejects.toThrow(NOT_TOLD);
        // The dock's origin, the dock's name for a page it carries, and a window that is not the top one.
        const stray = await opened(DOCK, aWindow().window, "ex:6:main", { view: "ex" });
        expect([stray.app, stray.shell, stray.page]).toEqual(["ex", "home", true]);
        await expect(hostOf(stray).deps.submit(background(stray))).rejects.toThrow(NOT_TOLD);
        expect(submits).toHaveLength(before);
        // The same transaction through a page the dock's top window opened is signed.
        const carried = await opened(DOCK, dock.window, "ex:7:main", { view: "ex" });
        await hostOf(carried).deps.submit(background(carried));
        expect(submits).toHaveLength(before + 1);
    });

    it("WHAT THE KEY STORE'S SIDE SAYS OF A FAILURE IS HANDED ON AS IT IS: with its mark that the signed transaction had left for the node, and with no mark where it had none", async () => {
        const page = await opened(DOCK, dock.window, "ex:8:main", { view: "ex" });
        await switches.set(CHAIN, "alice", "ex", true, REASON);
        const failedWith = () => hostOf(page).deps.submit(background(page)).then(() => undefined, (e: Error & { sent?: unknown }) => [e.message, e.sent]);
        keyStoreFails.push(Object.assign(new Error("chain: the order is gone"), { sent: true }));
        expect(await failedWith()).toEqual(["chain: the order is gone", true]);
        keyStoreFails.push(new Error("needs-user: the vault is locked"));
        expect(await failedWith()).toEqual(["needs-user: the vault is locked", undefined]);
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

    // (Not about the background: this file's frame is the one that reaches `sign`, so what `sign` hands the host is held here.)
    it("WHAT THE KEY STORE'S SIDE READ of the actions' answers is handed to the host that asked, with the block; said by nobody, it is not there", async () => {
        const page = await opened(DOCK, dock.window, "notes:2:main", { view: "notes" });
        const own = (): SubmitRequest => ({ actions: [{ service: "notes", method: "save", data: new Uint8Array([1]) }], confirm: false, app: "notes", origin: "notes", under: undefined, fuel: 0, channel: page });
        expect(await hostOf(page).deps.submit(own())).toEqual({ id: "", block: 5, floor: 5 });
        keyStoreSays.answers = [Uint8Array.of(7, 0, 0, 0), new Uint8Array(0)];
        try {
            expect(await hostOf(page).deps.submit(own())).toEqual({ id: "", block: 5, floor: 5, answers: [Uint8Array.of(7, 0, 0, 0), new Uint8Array(0)] });
        } finally {
            keyStoreSays.answers = undefined;
        }
    });

    // (Not about the background either: in a role nothing is signed, and what the dock is handed is held to this answer, roles-handed.ts.)
    // THE FAULT: the door's answer is dropped at the frame, and a role's send is handed to the dock held to nothing.
    it("THE DOOR'S ANSWER GOES WITH THE TRANSACTION to where it is handed on: the checked actions, as the person's", async () => {
        const page = await opened(DOCK, dock.window, "notes:3:main", { view: "notes" });
        const save = { service: "notes", method: "save", data: new Uint8Array([1]) };
        await hostOf(page).deps.submit({ actions: [save], confirm: false, app: "notes", origin: "notes", under: undefined, fuel: 0, channel: page });
        expect(submits.at(-1)!.checked).toMatchObject({ branch: "own", actions: actionsOf(packTransaction([{ sender: "alice", ...save }])) });
    });

    // (A page adds another app's action with nobody's word: the broker then says the person is to be asked, and the door refuses.)
    // THE FAULTS: the transaction is handed on before the door has answered, or whatever it answered: in a role the dock would
    // be posted an action nobody allowed. And: the page's own send is not handed on as told the role.
    it("WHAT THE DOOR REFUSES IS HANDED ON TO NOBODY while a role is in use: a page's transaction with an action of another app that nobody allowed", async () => {
        // (A channel of the dock's own, opened here: this test leans on no other's.)
        await opened(DOCK, dock.window, "dock:2");
        const roles = (id: number) => vi.waitFor(() => expect(dock.got.find((g) => g.message.payload?.kind === "roles" && g.message.payload.id === id)?.message.payload.ok).toBe(true));
        say(DOCK, dock.window, { channel: "dock:2", action: "roles-use", id: 802, as: "alice", account: "team", stack: ["team"] });
        await roles(802);
        try {
            // (Opened while the role is in use: its plugin is told the role from its start.)
            const page = await opened(DOCK, dock.window, "notes:4:main", { view: "notes" });
            const save = { service: "notes", method: "save", data: new Uint8Array([1]) };
            const own = (): SubmitRequest => ({ actions: [save], confirm: false, app: "notes", origin: "notes", under: undefined, fuel: 0, channel: page });
            const unasked = (): SubmitRequest => ({ ...own(), actions: [save, { service: "tokens", method: "credit", data: new Uint8Array([2]) }], confirm: true });
            const before = submits.length;
            // In a role indeed: the page's own send is handed on as told the role.
            await hostOf(page).deps.submit(own());
            expect(submits.at(-1)!.told).toBe("team");
            await expect(hostOf(page).deps.submit(unasked())).rejects.toThrow("this needs your confirmation, which this client cannot ask for yet");
            expect(submits).toHaveLength(before + 1);
        } finally {
            say(DOCK, dock.window, { channel: "dock:2", action: "roles-use", id: 803, as: "alice" });
            await roles(803);
        }
    });
});

// (Not about the background: the frame's own check of a page's transaction that comes with a FUEL PREFIX. Kept in this
// file for its frame: the same stand-ins, an app's page at its own address, and each case a frame of its own.)
describe("WHO BILLS, AT THE FRAME THAT SIGNS: read from the chain by the frame itself, with the user's token, by the door its other chain reads use", () => {
    const number = (name: string) => accountNumber(name)!;
    // (The node of a case is that case's: what this document fetches with is put back after each.)
    const fetchBefore = globalThis.fetch;
    afterEach(() => void vi.stubGlobal("fetch", fetchBefore));
    /** A refill of alice's fuel as the plugins of `bills` and of the wallet build it. */
    const refill = (bills: string) => [
        {
            service: "tokens",
            method: "transfer",
            data: packTransfer({
                token: 1,
                from: { trustee: number("alice"), beneficiary: number("alice"), kind: 0, tag: 0n },
                to: { trustee: number(bills), beneficiary: number("alice"), kind: 31, tag: 0n },
                amount: 700n,
                memo: "Refilling resource buffer",
                data: new Uint8Array(0),
                flags: 0,
                terms: 0,
            }),
        },
        { service: bills, method: "refresh_res", data: NO_ARGUMENTS },
    ];
    /**
     * THE NODE: who bills (`bills`: the body `transact` answers, or "refused": that request is refused), the billing
     * token as the app named `meter` says it, and alice's first fuel with it (1000 units). `whoBills`: each time the
     * first question was asked, as [address, the Authorization header].
     */
    const node = (world: { bills: unknown }) => {
        const whoBills: [string, unknown][] = [];
        vi.stubGlobal(
            "fetch",
            vi.fn(async (url: unknown, init?: { body?: unknown; headers?: Record<string, string> }) => {
                const body = String(init?.body);
                const first = body === "query { billingService }";
                if (first) whoBills.push([String(url), init?.headers?.Authorization]);
                return {
                    ok: !(first && world.bills === "refused"),
                    text: async () =>
                        first
                            ? JSON.stringify(world.bills)
                            : body.includes("history(")
                              ? JSON.stringify({ data: { history: { edges: [{ node: { transfer: { tokenId: 1, to: { trustee: "meter", beneficiary: "alice", kind: 31, tag: "0" }, amount: "1000" } } }] } } })
                              : JSON.stringify({ data: { getBillingConfig: { enabled: true, token: 1 } } }),
                };
            }),
        );
        return whoBills;
    };
    /** A page of `app` at its own address (a frame of its own), and its send of one own action behind a refill built for `bills`. */
    const pageOf = async (app: string, bills = "meter") => {
        const page = await opened(`https://${app}.${NETWORK}`, aWindow().window, "c");
        const own = { service: app, method: "buy", data: new Uint8Array([1]) };
        const send = () => hostOf(page).deps.submit({ actions: [...refill(bills), own], confirm: false, app, origin: app, under: undefined, fuel: 2, channel: page });
        return { send };
    };
    const ANOTHERS = (app: string) => `host: an action of another service is not signed for a page of ${app} unasked`;

    // THE FAULT: the frame takes who bills from the host that handed the transaction on (or from a name written down), and asks the chain nothing.
    it("THE CHAIN NAMES AN APP: the frame asks `transact` itself, with the user's token, and a refill built for that app passes its check, which says two actions led", async () => {
        const asked = node({ bills: { data: { billingService: "meter" } } });
        const { send } = await pageOf("shop");
        const before = submits.length;
        await send();
        expect([submits.length - before, (submits.at(-1)!.checked as { fuel?: number }).fuel, asked]).toEqual([1, 2, [[`https://transact.${NETWORK}/graphql`, "Bearer t"]]]);
        // KEPT for the frame's life: the next send is checked without asking again.
        await send();
        expect([submits.length - before, asked.length]).toEqual([2, 1]);
    });
    // THE FAULT: a refill is whatever the sender marked as one: the frame holds the shape to no app, or to the app the prefix itself names.
    it("a refill built for another app than the chain names to this frame is refused, whatever the host took it for", async () => {
        node({ bills: { data: { billingService: "meter" } } });
        const { send } = await pageOf("depot", "ledger");
        const before = submits.length;
        await expect(send()).rejects.toThrow("fuel: fuel action 2 is not meter.refresh_res");
        expect(submits.length).toBe(before);
    });
    // THE FAULT: "the node refused" is kept as "nobody bills" (the refill never returns in this frame), or is taken for the usual app.
    it("THE READ FAILS, THEN ANSWERS: refused (401 to a visitor, say) the prefix is another service's action and nothing is handed on; the next send asks again and is handed on", async () => {
        const world = { bills: "refused" as unknown };
        const asked = node(world);
        const { send } = await pageOf("store");
        const before = submits.length;
        await expect(send()).rejects.toThrow(ANOTHERS("store"));
        expect([submits.length - before, asked.length]).toEqual([0, 1]);
        world.bills = { data: { billingService: "meter" } };
        await send();
        expect([submits.length - before, asked.length]).toEqual([1, 2]);
    });
    // THE FAULT: "nobody bills" is asked for again at every transaction, or a prefix is passed where nobody bills.
    it("THE CHAIN SAYS NOBODY BILLS: the prefix is another service's action, and that answer is kept", async () => {
        const asked = node({ bills: { data: { billingService: null } } });
        const { send } = await pageOf("market");
        const before = submits.length;
        await expect(send()).rejects.toThrow(ANOTHERS("market"));
        await expect(send()).rejects.toThrow(ANOTHERS("market"));
        expect([submits.length - before, asked.length]).toEqual([0, 1]);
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

describe("TOLD: the host's word that an app sent a transaction in the background is posted to the dock's top page, and to no other window", () => {
    const acted = (words = WORDS) => ({ kind: "dock-background-acted" as const, session: 1, app: "ex", at: 1_800_000_000_000, fuel: "", applied: true, words });
    /** What a window was posted of that kind. */
    const heard = (w: ReturnType<typeof aWindow>) => w.got.filter((g) => g.message?.payload?.kind === "dock-background-acted");

    it("on the channel of a page the dock carries: to the dock's top window, at the dock's origin, in the envelope a page's messages come in, with the host's words as they are", async () => {
        const page = await opened(DOCK, dock.window, "ex:20:main", { view: "ex" });
        const before = heard(dock).length;
        page.send(acted());
        await vi.waitFor(() => expect(heard(dock)).toHaveLength(before + 1));
        expect(heard(dock).at(-1)).toEqual({ message: { type: CLIENT_PLUGIN_MESSAGE, channel: "ex:20:main", payload: acted() }, to: DOCK });
    });

    it("NOBODY ELSE HEARS IT: not an app's page at its own address, not a page of the dock's origin in a window that is not this frame's parent at the top", async () => {
        const ex = aWindow();
        const own = await opened(`https://ex.${NETWORK}`, ex.window, "own:20");
        const stray = aWindow();
        const strayPage = await opened(DOCK, stray.window, "ex:21:main", { view: "ex" });
        const before = heard(dock).length;
        own.send(acted("said on the app's page at its own address"));
        strayPage.send(acted("said on a page that is not under the top window"));
        // (What is said after them, on a page the dock's top window opened, has arrived: so would they have.)
        const carried = await opened(DOCK, dock.window, "chat:20:main", { view: "chat" });
        carried.send(acted("said on a page the dock carries"));
        await vi.waitFor(() => expect(heard(dock).length).toBeGreaterThan(before));
        expect(heard(dock).slice(before).map((g) => [g.message.channel, g.message.payload.words])).toEqual([["chat:20:main", "said on a page the dock carries"]]);
        expect([heard(ex), heard(stray)]).toEqual([[], []]);
    });

    it("THE DOCK ENTERED AS ANOTHER ACCOUNT than the one it was sent as is not told what that account's app did", async () => {
        const page = await opened(DOCK, dock.window, "ex:22:main", { view: "ex" });
        expect(hostOf(page).deps.user).toBe("alice");
        const before = heard(dock).length;
        who.account = "bob";
        try {
            page.send(acted("alice's, while the dock is bob's"));
            // (The dock's own list, asked after it and read by the same record, has been answered: bob's.)
            say(DOCK, dock.window, { channel: "ex:22:main", action: "background-list", id: 930 });
            await answerTo("ex:22:main", 930);
        } finally {
            who.account = "alice";
        }
        page.send(acted("alice's, while the dock is alice's"));
        await vi.waitFor(() => expect(heard(dock).length).toBeGreaterThan(before));
        expect(heard(dock).slice(before).map((g) => g.message.payload.words)).toEqual(["alice's, while the dock is alice's"]);
    });
});
