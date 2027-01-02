// WHICH CALLS ONLY READ, SAID AT THE SUPERVISOR'S FRAME (frame.ts `onlyReads`; ../../../DOCK-APPS.md, section 14).
// The dock's page asks an app's plugin for itself on a channel of its own (`dock/<app>`: the dock's, and no page of
// the app). THERE A CALL ONLY READS UNLESS THE DOCK SAYS A PRESS OF THE PERSON IS BEHIND IT (`intent: true`), and a
// live query only reads whatever is said: so a caller that says nothing opens nothing. Everywhere else (a page of an
// app, at its own address or carried by the dock; the dock's own page with its own plugin) a call
// is the page's own, as it was, whatever the message says. The frame decides, where the channel is known; the host
// is handed the word (`reads`) and hands it to the broker with the call (host-reads-only.test.ts).
// (The host here is a stand-in that records what it was handed.)
import { CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { beforeAll, describe, expect, it, vi } from "vitest";

import type { Channel } from "./host";

type Call = { channel: Channel; id: number; method: string; reads: unknown };
type Live = { channel: Channel; id: number; reads: unknown };
const hosts = vi.hoisted(() => ({ made: [] as { calls: unknown[]; lives: unknown[] }[] }));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        seen = { calls: [] as Call[], lives: [] as Live[] };
        constructor() {
            hosts.made.push(this.seen);
        }
        attach() {}
        detach() {}
        call(channel: Channel, id: number, method: string, _args: string, _beside?: unknown, reads?: unknown) {
            this.seen.calls.push({ channel, id, method, reads });
        }
        live(channel: Channel, id: number, _query: Uint8Array, reads?: unknown) {
            this.seen.lives.push({ channel, id, reads });
        }
        notBelow() {}
        end() {}
    },
}));

const NETWORK = "net.example:8443";
const until = async (there: () => boolean) => {
    for (let i = 0; i < 250 && !there(); ++i) await new Promise((r) => setTimeout(r, 20));
    expect(there()).toBe(true);
};
/** What this frame posted to a page's window, every window's in the order posted. */
const told: { channel: string; payload: { kind: string; id?: number } }[] = [];
const pageWindow = () => ({ postMessage: (message: (typeof told)[number]) => void told.push(message) }) as unknown as Window;

let handle: (event: MessageEvent) => void;
beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    const { createClientPluginHost } = await import("./frame");
    const frame = createClientPluginHost({ identity: async () => ({ user: undefined, token: undefined }), submit: async () => ({ block: 0, floor: 0 }) }, Promise.resolve("c0ffee"));
    handle = frame.handle;
});
const callsOf = () => hosts.made.flatMap((h) => h.calls) as Call[];
const livesOf = () => hosts.made.flatMap((h) => h.lives) as Live[];
let nextId = 0;
/** The one window of each origin's app here: a channel belongs to the window and origin that opened it. */
const windows = new Map<string, Window>();
/** A channel of `origin`'s app's window, as the frame was asked to open it; `call` and `live` post on it and answer what the host was handed for them. */
const opened = (origin: string, channel: string, open: object = {}) => {
    const window = windows.get(origin) ?? pageWindow();
    windows.set(origin, window);
    const post = (more: object) => handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel, ...more }, origin: `https://${origin}.${NETWORK}`, source: window } as unknown as MessageEvent);
    post({ action: "open", ...open });
    return {
        call: async (more: object = {}): Promise<Call> => {
            const id = ++nextId;
            post({ action: "call", id, method: "m", args: "{}", ...more });
            await until(() => callsOf().some((c) => c.id === id));
            return callsOf().find((c) => c.id === id)!;
        },
        live: async (more: object = {}): Promise<Live> => {
            const id = ++nextId;
            post({ action: "live", id, query: new Uint8Array([1, 2]), ...more });
            await until(() => livesOf().some((l) => l.id === id));
            return livesOf().find((l) => l.id === id)!;
        },
    };
};

describe("on the dock's own channel to an app's plugin (`dock/<app>`)", () => {
    it("a call that says nothing ONLY READS: the host is handed the word, for that app's plugin, on a channel that is the dock's and no page", async () => {
        const dock = opened("home", "dock/shop", { view: "shop" });
        const call = await dock.call();
        expect({ app: call.channel.app, shell: call.channel.shell, page: call.channel.page }).toEqual({ app: "shop", shell: "home", page: undefined });
        expect(call.reads).toBe(true);
    });

    it("a call the dock says a press is behind (`intent: true`) is NOT one: the host is handed no word, and the call is as a page's own", async () => {
        const dock = opened("home", "dock/shop", { view: "shop" });
        expect((await dock.call({ intent: true })).reads).toBeUndefined();
        // (And the next one that says nothing only reads again: the word is each call's.)
        expect((await dock.call()).reads).toBe(true);
    });

    it("anything but `true` says nothing: such a call only reads", async () => {
        const dock = opened("home", "dock/shop", { view: "shop" });
        for (const intent of ["true", 1, {}, [true], null, false]) expect((await dock.call({ intent })).reads, JSON.stringify(intent)).toBe(true);
        // (Nor does a word that it does NOT only read: there is no such word.)
        expect((await dock.call({ reads: false })).reads).toBe(true);
    });

    it("a live query ONLY READS, whatever the message says", async () => {
        const dock = opened("home", "dock/shop", { view: "shop" });
        expect((await dock.live()).reads).toBe(true);
        expect((await dock.live({ intent: true })).reads).toBe(true);
        expect((await dock.live({ reads: false })).reads).toBe(true);
    });
});

describe("everywhere else a call is the page's own, as it was, whatever the message says", () => {
    it("the dock's own page with its own plugin (`dock/home`, which names no view): a page of that app", async () => {
        const dock = opened("home", "dock/home");
        const call = await dock.call();
        expect({ app: call.channel.app, shell: call.channel.shell, page: call.channel.page }).toEqual({ app: "home", shell: undefined, page: true });
        expect(call.reads).toBeUndefined();
        expect((await dock.live()).reads).toBeUndefined();
    });

    it("a page of an app that the dock carries", async () => {
        const carried = opened("home", "7/c", { view: "shop" });
        const call = await carried.call();
        expect({ app: call.channel.app, shell: call.channel.shell, page: call.channel.page }).toEqual({ app: "shop", shell: "home", page: true });
        expect(call.reads).toBeUndefined();
        expect((await carried.live()).reads).toBeUndefined();
        // (A page cannot have its own call held to reading either: the word is the frame's, for the dock's channels.)
        expect((await carried.call({ reads: true })).reads).toBeUndefined();
    });

    it("a page at the app's own address", async () => {
        const page = opened("shop", "c");
        const call = await page.call({ reads: true });
        expect({ app: call.channel.app, shell: call.channel.shell, page: call.channel.page }).toEqual({ app: "shop", shell: undefined, page: true });
        expect(call.reads).toBeUndefined();
        expect((await page.live({ reads: true })).reads).toBeUndefined();
    });

    it("a page at the reserved name `cli` that names no view: a page of its own app, as any other", async () => {
        const page = opened("cli", "c");
        const call = await page.call();
        expect({ app: call.channel.app, shell: call.channel.shell, page: call.channel.page }).toEqual({ app: "cli", shell: undefined, page: true });
        expect(call.reads).toBeUndefined();
    });
});

describe("a channel that was refused at its `open` is no channel: a call on it reaches no host", () => {
    it("the dock's `open` that says `terminal`; a page at the reserved name `cli` that names a view", async () => {
        const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
        try {
            opened("home", "9/t", { view: "shop", terminal: true });
            opened("cli", "t", { view: "shop" });
            expect(said.mock.calls.map((c) => c[0])).toEqual([
                "client host: a page of home opened a channel marked as a terminal's: refused (no channel is marked so)",
                "client host: a page of cli named the app it is a view of: refused (only the dock does)",
            ]);
            const refused = [++nextId, ++nextId];
            const call = (origin: string, channel: string, id: number) =>
                handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel, action: "call", id, method: "m", args: "{}" }, origin: `https://${origin}.${NETWORK}`, source: windows.get(origin) } as unknown as MessageEvent);
            call("home", "9/t", refused[0]);
            call("cli", "t", refused[1]);
            // (The call each window makes next, on a channel that is open, is handed over: the two before it were not.)
            const carried = await opened("home", "9/c", { view: "shop" }).call();
            expect({ app: carried.channel.app, shell: carried.channel.shell, page: carried.channel.page }).toEqual({ app: "shop", shell: "home", page: true });
            await opened("cli", "c2").call();
            expect(callsOf().filter((c) => refused.includes(c.id))).toEqual([]);
        } finally {
            said.mockRestore();
        }
    });

    // (The page library's guard takes an `open` whatever it says of `terminal`: the refusal is this frame's alone.)
    it("an `open` that says `terminal` is refused WHOLE, WHATEVER IT SAYS (true, false, a word, a number, null, an object), from the dock's page and from an app's own: no call on it reaches a host, the page is posted nothing, and the console says so", async () => {
        const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
        try {
            const refused: number[] = [];
            const channels: string[] = [];
            [true, false, "yes", 1, null, {}].forEach((terminal, n) => {
                for (const [origin, channel, open] of [
                    ["home", `6/t${n}`, { view: "shop" }],
                    ["shop", `t${n}`, {}],
                ] as const) {
                    opened(origin, channel, { ...open, terminal });
                    const id = ++nextId;
                    handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel, action: "call", id, method: "m", args: "{}" }, origin: `https://${origin}.${NETWORK}`, source: windows.get(origin) } as unknown as MessageEvent);
                    refused.push(id);
                    channels.push(channel);
                }
            });
            // (The call each window makes next, on a channel that is open, is handed over: the twelve before it were not.)
            await opened("home", "6/c", { view: "shop" }).call();
            await opened("shop", "c6").call();
            expect(callsOf().filter((c) => refused.includes(c.id))).toEqual([]);
            expect(told.filter((m) => channels.includes(m.channel))).toEqual([]);
            expect(said.mock.calls.map((c) => c[0])).toEqual(
                channels.map((channel) => `client host: a page of ${channel.startsWith("6/") ? "home" : "shop"} opened a channel marked as a terminal's: refused (no channel is marked so)`),
            );
        } finally {
            said.mockRestore();
        }
    });
});

// Three requests that were a terminal page's (`view-module`, `views`, `host-answer`) are no requests of the page
// library's any more: its type and its guard do not know them. This frame takes only what that guard knows (frame.ts,
// the `handle` it gives out), so a message that says one of them is dropped before any channel is looked at: it is
// not handed on as a call, and nobody is answered.
describe("`view-module`, `views` and `host-answer` are no requests of this frame's, on a channel that is open", () => {
    it("they reach no host and are answered nothing: from an app's page, from a page the dock carries, and on the dock's own channel to an app's plugin", async () => {
        const asked: number[] = [];
        for (const [origin, channel, open] of [
            ["shop", "v", {}],
            ["home", "8/v", { view: "shop" }],
            ["home", "dock/shop", { view: "shop" }],
        ] as const) {
            const page = opened(origin, channel, open);
            const post = (more: object) => handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel, ...more }, origin: `https://${origin}.${NETWORK}`, source: windows.get(origin) } as unknown as MessageEvent);
            const ids = [++nextId, ++nextId, ++nextId];
            post({ action: "view-module", id: ids[0] });
            post({ action: "views", id: ids[1], apps: ["shop", "tokens"] });
            post({ action: "host-answer", id: ids[2], ok: true, json: "[]" });
            asked.push(...ids);
            // (The call the same window makes next on that channel is handed over: the three before it were read by then.)
            await page.call();
        }
        expect(callsOf().filter((c) => asked.includes(c.id))).toEqual([]);
        expect(told.filter((m) => asked.includes(m.payload?.id as number))).toEqual([]);
    });
});

// A FRAME THAT SHOWS ONE STORED ACTION has a channel of the dock's own naming, `show/<ticket>` (host.ts
// `Channel.ticket`; shared-ui/lib/show-record.ts). The dock names a carried page's channel after the app and the page, so no page has
// such a name; whoever else says one is refused at the `open`. The dock says with it the number of the host the ticket
// was said on (`session`): the channel carries it to its host, and an `open` that says none is refused.
describe("the channel of a frame that shows one stored action (`show/<ticket>`)", () => {
    it("named by the dock for an app, it is that app's channel with the ticket's number, the session the dock said and no page: the host is handed its calls and its live queries on it; a page the dock carries has no ticket and no session, whatever its `open` says", async () => {
        const frame = opened("home", "show/7", { view: "shop", session: 31 });
        const [call, live, carried] = [await frame.call(), await frame.live(), await opened("home", "11/c", { view: "shop", session: 31 }).call()];
        expect([call.channel, live.channel, carried.channel].map((channel) => ({ app: channel.app, shell: channel.shell, page: channel.page, ticket: channel.ticket, session: channel.session }))).toEqual([
            { app: "shop", shell: "home", page: undefined, ticket: 7n, session: 31 },
            { app: "shop", shell: "home", page: undefined, ticket: 7n, session: 31 },
            { app: "shop", shell: "home", page: true, ticket: undefined, session: undefined },
        ]);
    });

    it("named by the dock with a ticket's number and NO SESSION, or with what is no host's number, it OPENS NOTHING: no call on it reaches a host, the page is posted nothing, and the console says so", async () => {
        const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
        try {
            const refused: number[] = [];
            const sessions = [undefined, 0, -3, 1.5, "31", 2 ** 53, null];
            sessions.forEach((session, i) => {
                const channel = `show/${40 + i}`;
                opened("home", channel, { view: "shop", ...(session === undefined ? {} : { session }) });
                const id = ++nextId;
                handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel, action: "call", id, method: "m", args: "{}" }, origin: `https://home.${NETWORK}`, source: windows.get("home") } as unknown as MessageEvent);
                refused.push(id);
            });
            // (The call the same window makes next, on a channel that is open, is handed over: the seven before it were not.)
            await opened("home", "13/c", { view: "shop" }).call();
            expect([callsOf().filter((c) => refused.includes(c.id)), told.filter((m) => /^show\/4[0-6]$/.test(m.channel)), said.mock.calls.map((c) => c[0])]).toEqual([
                [],
                [],
                sessions.map(() => "client host: a page of home opened a channel that shows a stored action and named no session: refused (the dock says the session its ticket came in)"),
            ]);
        } finally {
            said.mockRestore();
        }
    });

    it("named by a page at its own address, by the dock's page for itself, or by the dock with what is no ticket's number, it OPENS NOTHING: no call on it reaches a host, the page is posted nothing, and the console says so", async () => {
        const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
        try {
            const refused: number[] = [];
            const opens = [
                ["shop", "show/9", {}],
                ["home", "show/8", {}],
                ["home", "show/0", { view: "shop" }],
                ["home", "show/x", { view: "shop" }],
                ["home", "show/", { view: "shop" }],
                ["home", "show/18446744073709551616", { view: "shop" }],
            ] as const;
            for (const [origin, channel, open] of opens) {
                opened(origin, channel, open);
                const id = ++nextId;
                handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel, action: "call", id, method: "m", args: "{}" }, origin: `https://${origin}.${NETWORK}`, source: windows.get(origin) } as unknown as MessageEvent);
                refused.push(id);
            }
            // (The call each window makes next, on a channel that is open, is handed over: the six before it were not.)
            await opened("home", "12/c", { view: "shop" }).call();
            await opened("shop", "c12").call();
            expect([
                callsOf().filter((c) => refused.includes(c.id)),
                told.filter((m) => opens.some(([, channel]) => channel === m.channel)),
                said.mock.calls.map((c) => c[0]),
            ]).toEqual([
                [],
                [],
                opens.map(([origin]) => `client host: a page of ${origin} opened a channel named as one that shows a stored action: refused (only the dock names one, by a ticket's number)`),
            ]);
        } finally {
            said.mockRestore();
        }
    });
});
