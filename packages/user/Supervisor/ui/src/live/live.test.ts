// The feed of installed apps: live/ with a fake socket and fake plugins.
// (`Supervisor.asPage`, the turn these are given, is tested in
// as-page.test.ts.)
import { buildLiveAppsRequest } from "@psibase/common-lib/messaging";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { type CallHandler } from "../window-messaging";
import { registerLiveApps } from "./feed";
import { ACCESS_WORDS } from "./grants";
import { type AsPage, HOME_PAGE_APP, NeedsUser, NotAllowed } from "./home-page";
import { liveCodec } from "./psio";
import { createLiveSocket } from "./socket";

// The network is called "net"; the home page is the app `www`.
vi.mock("../utils", () => ({
    networkNamePromise: Promise.resolve("net"),
    // As utils.ts reads it, with this supervisor at supervisor.psibase.localhost.
    serviceFromOrigin: (origin: string) => {
        const { hostname } = new URL(origin);
        const [first, ...root] = hostname.split(".");
        return root.join(".") === "psibase.localhost" ? first : undefined;
    },
}));

const HOME = "https://www.psibase.localhost";
const NOT_ALLOWED = {
    code: "not-allowed",
    text: "This app does not share anything with this page.",
};
const PLUGIN_ERROR = { code: "plugin-error", text: "The app's plugin could not be used." };
const TOKENS = accountNumber("tokens");
const CHAT = accountNumber("chat");
const TRANSACT = accountNumber("transact");

const toHex = (bytes: Uint8Array) =>
    Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");

// What Python psio (the node tests' client, test_ui_events.py) packs:
//   Request(token='', subscribe=[Filter(transact, 1 << 55, 1)])
//   Request(token='tok', query=Query(7, tokens, '/graphql', None, None,
//                                    '{ wallet }', 5, 2))
//   Request(unsubscribe=[tokens])
const PYTHON = {
    first:
        "0c0000000c0000000d0000000e000000010001040000000a00" +
        "0000b8f5f1d21f0a12000000000000800001",
    query:
        "100000001000000014000000150000001600000001746f6b0000240000000700" +
        "000000000000f46aa61f240000002c0000002d0000002e000000390000004100" +
        "00002f6772617068716c0000017b2077616c6c6574207d0500000000000000" +
        "02",
    unsubscribe: "080000000800000009000000000100000000f46aa61f",
};

// The node's messages, laid out as own-events.test.ts holds them against
// Python's bytes. Every record starts with the size of its fixed part.
const u16 = (n: number) => [n & 255, (n >> 8) & 255];
const u32 = (n: number) => [n & 255, (n >> 8) & 255, (n >> 16) & 255, n >>> 24];
const u64 = (n: bigint) =>
    Array.from({ length: 8 }, (_, i) => Number((n >> BigInt(8 * i)) & 255n));
const message = (...parts: number[][]) => new Uint8Array(parts.flat()).buffer;
const UI = 1n << 56n;
/** A packed UiEventBody. */
const body = (service: bigint, type: bigint, ...data: number[]) => [
    ...u16(18),
    ...u64(service),
    ...u64(type),
    ...u16(18),
    ...data,
];
const events = (block: number, sub: number, ...bodies: number[][]) => {
    let at = 4 * bodies.length;
    const starts = bodies.map((b) => u32((at += b.length) - b.length));
    // [1][16][block][sub][where the list is][the block's time]: the time is not passed to an app
    return message([1], u32(16), u32(block), u32(sub), u32(16), u32(1766102400), ...starts, ...bodies);
};
const result = (sub: number, block: number, status: number, text: string) =>
    message([3], u32(14), u32(sub), u32(block), u16(status), u32(14), [
        ...new TextEncoder().encode(text),
    ]);
const reset = (block: number) => message([2], [4], u32(block));
/** The node's answer to the plain subscription to blocks. */
const takenAsSubscriber = (block: number) => message([0], [4], u32(block));
const gap = (sub: number, oldest: number) =>
    message([4], [8], u32(sub), u32(oldest));

// The records of the socket once more, to read what was sent and to make
// the node's block event; the test may use psio directly.
const psio = await import("../../../../../../external/psio/js/src/index");
const Sent = (() => {
    const { record, optional, list, utf8, u8, u32, u64 } = psio;
    return record("EventSocketRequest", {
        token: optional(utf8),
        unsubscribe: optional(list(u64)),
        subscribe: optional(
            list(record("F", { service: u64, mask: optional(u64), kinds: optional(u8) })),
        ),
        query: optional(
            record("Q", {
                sub: u32,
                service: u64,
                target: utf8,
                method: optional(utf8),
                contentType: optional(utf8),
                body: optional(utf8),
                mask: optional(u64),
                kinds: optional(u8),
            }),
        ),
    });
})();
const BlockEvent = psio.record("BlockEvent", {
    blockNum: psio.u32,
    time: psio.i64,
    producer: psio.u64,
    commitNum: psio.u32,
    blockId: psio.fixedBytes(32),
    previous: psio.fixedBytes(32),
});
/** The node's event for `block`, made at `ms` since the epoch. */
const blockEvent = (block: number, ms: number) =>
    body(
        TRANSACT,
        UI | (1n << 55n),
        ...BlockEvent.encode({
            blockNum: block,
            time: BigInt(ms) * 1000n,
            producer: accountNumber("prod"),
            commitNum: block - 1,
            blockId: new Uint8Array(32).fill(1),
            previous: new Uint8Array(32).fill(2),
        }),
    );
const blockDone = (block: number, ms: number) => events(block, 0, blockEvent(block, ms));

class FakeSocket {
    static all: FakeSocket[] = [];
    sent: Uint8Array[] = [];
    closed = false;
    binaryType = "";
    onopen?: (() => void) | null;
    onmessage?: ((message: { data: ArrayBuffer | string }) => void) | null;
    onclose?: ((event?: { code: number }) => void) | null;
    onerror?: (() => void) | null;
    constructor(readonly url: string) {
        FakeSocket.all.push(this);
    }
    send(data: unknown) {
        // Only bytes are sent: a string would be a text frame.
        expect(data).toBeInstanceOf(Uint8Array);
        this.sent.push(data as Uint8Array);
    }
    close() {
        this.closed = true;
    }
    /** What was sent from the `from`th message on, unpacked. */
    read(from = 0) {
        return this.sent.slice(from).map((bytes) => Sent.decode(bytes));
    }
}

// Fake plugins. A view is one byte: how many events it was given. An
// event whose data ends in 0xff does not fit; one that ends in 0xee makes
// the plugin fail.
const card = (state: Uint8Array) => ({
    title: "Tokens",
    lines: [{ label: "events", value: String(state[0]) }],
    link: "/",
});
const plugin = (query: string) => ({
    query: () => ({ target: "/graphql", body: query, mask: undefined, kinds: undefined }),
    open: (_answer: Uint8Array, _block: number) => new Uint8Array([0]),
    apply: (state: Uint8Array, block: number, bodies: Uint8Array[]) => {
        if (bodies.some((b) => b.at(-1) === 0xee)) throw new Error("it broke");
        return {
            state: new Uint8Array([state[0] + bodies.length]),
            notices: bodies.map((b) => ({
                title: `event ${b.at(-1)} of block ${block}`,
                text: "memo",
                link: "/",
            })),
            restart: bodies.some((b) => b.at(-1) === 0xff),
        };
    },
    summary: card,
});
type Plugin = { [method: string]: (...params: any[]) => unknown };

/** The tokens: secrets that must reach the node and nothing else. */
// What the node admits the socket with (the guest's token).
const ADMISSION = "SECRET-admission";
// The first message: PYTHON.first with the admission token in it.
const FIRST =
    "0c0000000c0000001d0000001e00000001" +
    toHex(new TextEncoder().encode(ADMISSION)) +
    "0001040000000a000000b8f5f1d21f0a12000000000000800001";
const SESSION_TOKENS: Record<string, string> = {
    "tokens:alice": "SECRET-alice-tokens",
    "chat:alice": "SECRET-alice-chat",
    "www:alice": "SECRET-alice-www",
    "tokens:bob": "SECRET-bob-tokens",
};

const setUp = () => {
    FakeSocket.all = [];
    vi.stubGlobal("WebSocket", FakeSocket);
    localStorage.clear();
    const posted: { data: any; target: unknown }[] = [];
    vi.spyOn(window.parent, "postMessage").mockImplementation(((
        data: any,
        target: unknown,
    ) => void posted.push({ data, target })) as any);

    const world = {
        user: "alice" as string | undefined,
        /** What the node admits the socket with, as a turn reads it now. */
        admission: ADMISSION as string | undefined,
        /** What every turn waits for before it runs (and fails with, if it fails); none: nothing. */
        gate: undefined as Promise<void> | undefined,
        plugins: { tokens: plugin("{ wallet }"), chat: plugin("{ inbox }") } as Record<
            string,
            Plugin
        >,
        /** The apps the user said yes to on the prompt page, and each asking. */
        approved: new Set<string>(),
        asked: [] as { caller: string; words: string }[],
        /** The apps a plugin does not let read: by installed app. */
        distrusts: {} as Record<string, string[]>,
        /** Every turn asked of the supervisor, and every plugin call. */
        turns: [] as { origin: string; app: string | undefined }[],
        calls: [] as { app: string; method: string; params: unknown[] }[],
    };
    const asPage: AsPage = async (origin, app, run) => {
        world.turns.push({ origin, app });
        await (world.gate ?? Promise.resolve());
        if (app && !world.plugins[app]) throw new Error("Plugin download failed.");
        // The page's app, as the supervisor reads its origin.
        const first = new URL(origin).hostname.split(".")[0];
        const caller = first === "net" ? "www" : first;
        return run({
            caller,
            // Where the fake keeps who is signed in.
            userKeys: [{ key: "fake.current-user", value: localStorage.getItem("fake.current-user") }],
            askUser: (words) => {
                world.asked.push({ caller, words });
                if (!world.approved.has(caller)) throw new NeedsUser();
                return true;
            },
            user: world.user,
            admission: () => world.admission,
            token: (world.user && app && SESSION_TOKENS[`${app}:${world.user}`]) || undefined,
            loadMs: 3,
            view: (method, params) => {
                if (world.distrusts[app!]?.includes(caller)) throw new NotAllowed();
                world.calls.push({ app: app!, method, params });
                return world.plugins[app!][method](...params);
            },
        });
    };
    const handlers: CallHandler[] = [];
    registerLiveApps(handlers, asPage);

    /** A page at `origin` asks. What else it puts in the message is not read. */
    const ask = (
        origin: string,
        id: string,
        action: Parameters<typeof buildLiveAppsRequest>[1],
        app?: string,
    ) =>
        handlers[0].dispatch({
            data: {
                ...buildLiveAppsRequest(id, action, app),
                origin: HOME,
                caller: HOME_PAGE_APP,
                service: HOME_PAGE_APP,
                token: "theirs",
            },
            origin,
        } as MessageEvent);
    const payloads = (from = 0) => posted.slice(from).map((p) => p.data.payload);
    const feeds = (from = 0) =>
        payloads(from)
            .filter((p) => p.kind === "feed")
            .map((p) => p.feed);
    /** The answer to the request `id`, once it is there. */
    const answer = (id: string) =>
        vi.waitFor(() => {
            const found = posted.find((p) => p.data.id === id);
            expect(found).toBeDefined();
            return found!.data.payload;
        });
    const socketNo = (n: number) =>
        vi.waitFor(() => {
            expect(FakeSocket.all).toHaveLength(n);
            return FakeSocket.all[n - 1];
        });
    return { world, posted, ask, payloads, feeds, answer, socketNo };
};

/** Lets everything that is queued run, and timers up to `ms` fire. */
const run = (ms = 0) => vi.advanceTimersByTimeAsync(ms);
const say = (socket: FakeSocket, data: ArrayBuffer) => socket.onmessage!({ data });
const states = (feed: any) =>
    Object.fromEntries(feed.apps.map((a: any) => [a.app, a.state]));

beforeEach(() => {
    vi.useRealTimers();
});
afterEach(() => {
    // Ends the feed of the test before: a page that is not the home page
    // cannot, so the home page does.
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/** Subscribes (as the home page, if not said) and opens the socket; timers are fake from here. */
const subscribed = async (t: ReturnType<typeof setUp>, id = "feed", origin = HOME) => {
    t.ask(origin, id, "subscribe");
    const socket = await t.socketNo(FakeSocket.all.length + 1);
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    socket.onopen!();
    await run();
    return socket;
};

describe("the packed requests", () => {
    it("are byte for byte what the node's Python client packs", async () => {
        const { pack } = await liveCodec();
        expect(
            toHex(
                pack({
                    token: "",
                    subscribe: [{ service: TRANSACT, mask: 1n << 55n, kinds: 1 }],
                }),
            ),
        ).toBe(PYTHON.first);
        expect(
            toHex(
                pack({
                    token: "tok",
                    query: {
                        sub: 7,
                        service: TOKENS,
                        target: "/graphql",
                        body: "{ wallet }",
                        mask: 5n,
                        kinds: 2,
                    },
                }),
            ),
        ).toBe(PYTHON.query);
        expect(toHex(pack({ unsubscribe: [TOKENS] }))).toBe(PYTHON.unsubscribe);
    });

    it("reads the node's block event, and nothing else as one", async () => {
        const { blockEvent: read } = await liveCodec();
        const at = (bytes: number[]) => read(new Uint8Array(bytes), TRANSACT);
        expect(at(blockEvent(41, 1_700_000_000_123))).toEqual({
            block: 41,
            time: 1_700_000_000_123,
        });
        // Another event of the transaction service; the same bit from
        // another service; bytes that are no block event; no body at all.
        const data = blockEvent(41, 5).slice(20);
        expect(at(body(TRANSACT, UI | 1n, ...data))).toBeUndefined();
        expect(at(body(TOKENS, UI | (1n << 55n), ...data))).toBeUndefined();
        expect(at(body(TRANSACT, UI | (1n << 55n), 1, 2, 3))).toBeUndefined();
        expect(at([1, 2, 3])).toBeUndefined();
    });
});

describe("who may use it", () => {
    const WALLET = "https://tokens.psibase.localhost";
    const once = async (t: ReturnType<typeof setUp>, origin: string, action: any, app?: string) => {
        const id = `q${t.posted.length}-${action}`;
        t.ask(origin, id, action, app);
        const payload = await t.answer(id);
        // Told where it came from, and nowhere else.
        expect(t.posted.find((p) => p.data.id === id)!.target).toBe(origin);
        return payload;
    };

    it("is the home page by default; any other app is told it has not been granted", async () => {
        const t = setUp();
        expect(HOME_PAGE_APP).toBe("www");
        expect(await once(t, HOME, "granted")).toEqual({ kind: "granted", apps: ["www"] });
        expect(await once(t, HOME, "list")).toEqual({ kind: "apps", apps: ["tokens"] });
        // Whatever port it is served on.
        expect(await once(t, "https://www.psibase.localhost:8573", "list")).toEqual({
            kind: "apps",
            apps: ["tokens"],
        });
        const stored = localStorage.length;

        for (const origin of [
            WALLET,
            "https://supervisor.psibase.localhost",
            "https://mail.psibase.localhost",
        ])
            for (const action of ["subscribe", "list", "install", "remove", "granted", "revoke"])
                expect(await once(t, origin, action, "chat")).toEqual({ kind: "not-granted" });
        // A page that is no app of this network, whatever it calls itself,
        // is refused before anything is looked at.
        const turns = t.world.turns.length;
        for (const origin of ["https://www.evil.example", "https://www.psibase.localhost.evil.example"])
            for (const action of ["subscribe", "list", "install", "access", "granted"])
                expect(await once(t, origin, action, "chat")).toEqual({
                    kind: "error",
                    message: "Not an app of this network",
                });
        expect(t.world.turns).toHaveLength(turns);
        // Nothing was done for any of them: no plugin was called, the user
        // was not asked, no socket was opened and nothing was stored.
        expect(t.world.calls).toEqual([]);
        expect(t.world.asked).toEqual([]);
        expect(FakeSocket.all).toEqual([]);
        expect(localStorage.length).toBe(stored);
    });

    it("grants an app only when the user said yes on the prompt, and serves it then", async () => {
        const t = setUp();
        // Asking: the user has to decide. Nothing is granted meanwhile.
        expect(await once(t, WALLET, "access")).toEqual({ kind: "prompt" });
        expect(t.world.asked).toEqual([{ caller: "tokens", words: ACCESS_WORDS }]);
        expect(await once(t, WALLET, "list")).toEqual({ kind: "not-granted" });
        expect(await once(t, WALLET, "access")).toEqual({ kind: "prompt" });
        expect(await once(t, HOME, "granted")).toEqual({ kind: "granted", apps: ["www"] });

        // The user approved on the prompt page; the page asks again.
        t.world.approved.add("tokens");
        expect(await once(t, WALLET, "access")).toEqual({ kind: "access" });
        expect(await once(t, HOME, "granted")).toEqual({
            kind: "granted",
            apps: ["www", "tokens"],
        });
        expect(await once(t, WALLET, "list")).toEqual({ kind: "apps", apps: ["tokens"] });
        // Having it already: not asked again.
        const asked = t.world.asked.length;
        expect(await once(t, WALLET, "access")).toEqual({ kind: "access" });
        expect(await once(t, HOME, "access")).toEqual({ kind: "access" });
        expect(t.world.asked).toHaveLength(asked);
        // A granted app is not the home page: it cannot see or revoke access.
        for (const action of ["granted", "revoke"])
            expect(await once(t, WALLET, action, "www")).toEqual({
                kind: "error",
                message: "Only the home page may see or revoke access",
            });

        // The grant is the user's who made it: bob's list is the default.
        t.world.user = "bob";
        expect(await once(t, WALLET, "list")).toEqual({ kind: "not-granted" });
        // And nobody signed in cannot be asked.
        t.world.user = undefined;
        expect(await once(t, WALLET, "access")).toEqual({
            kind: "error",
            message: "Nobody is signed in",
        });
        t.world.user = "alice";

        // Its feed: the plugin calls are made as the granted page, here
        // the wallet's own, and its queries carry the user's token.
        const socket = await subscribed(t, "wallet-feed", WALLET);
        expect(t.world.turns.at(-1)).toEqual({ origin: WALLET, app: "tokens" });
        expect(socket.read(1)).toMatchObject([
            { token: "SECRET-alice-tokens", query: { service: TOKENS } },
        ]);
        expect(t.posted.filter((p) => p.data.id === "wallet-feed").every((p) => p.target === WALLET)).toBe(true);
    });

    it("lets the home page revoke: the app's feed ends and it cannot ask again", async () => {
        const t = setUp();
        t.world.approved.add("tokens");
        expect(await once(t, WALLET, "access")).toEqual({ kind: "access" });
        const socket = await subscribed(t, "wallet-feed", WALLET);
        say(socket, result(1, 40, 200, "{}"));
        await run();
        expect(states(t.feeds().at(-1))).toEqual({ tokens: "ready" });

        // The home page cannot revoke itself.
        expect((await once(t, HOME, "revoke", "www")).kind).toBe("error");
        expect(await once(t, HOME, "revoke", "tokens")).toEqual({ kind: "granted", apps: ["www"] });
        // The running feed: the next event is not given to any plugin, the
        // page is told, and the socket is closed.
        const calls = t.world.calls.length;
        say(socket, events(41, 1, body(TOKENS, UI | 2n, 1)));
        say(socket, blockDone(41, 1000));
        await run();
        expect(t.world.calls).toHaveLength(calls);
        expect(t.posted.filter((p) => p.data.id === "wallet-feed").at(-1)!.data.payload).toEqual({
            kind: "not-granted",
        });
        expect(socket.closed).toBe(true);
        vi.useRealTimers();
        expect(await once(t, WALLET, "list")).toEqual({ kind: "not-granted" });
        // The prompt still remembers the user's yes, so asking again would
        // not ask the user: it is refused instead.
        const asked = t.world.asked.length;
        expect(await once(t, WALLET, "access")).toEqual({
            kind: "error",
            message: "Access was revoked and cannot be asked for again",
        });
        expect(t.world.asked).toHaveLength(asked);
    });

    it("does not let a granted page see an app whose plugin refuses that page", async () => {
        const t = setUp();
        localStorage.setItem(
            "psibase.live-apps.installed.v1:alice",
            JSON.stringify(["tokens", "chat"]),
        );
        // The user granted "mail" the feed; tokens's plugin trusts the
        // home page for reading, not mail. chat's plugin trusts both.
        t.world.approved.add("mail");
        t.world.distrusts.tokens = ["mail"];
        const MAIL = "https://mail.psibase.localhost";
        expect(await once(t, MAIL, "access")).toEqual({ kind: "access" });
        const socket = await subscribed(t, "mail-feed", MAIL);
        expect(t.feeds().at(-1).apps).toEqual([
            { app: "tokens", state: "failed", error: NOT_ALLOWED },
            { app: "chat", state: "querying" },
        ]);
        // Nothing of tokens was asked of the node for mail.
        expect(socket.read(1).map((r) => r.query?.service)).toEqual([CHAT]);
        expect(socket.sent.map((b) => new TextDecoder().decode(b)).join()).not.toContain(
            "SECRET-alice-tokens",
        );
        // The home page, at the same time, is trusted by tokens.
        vi.useRealTimers();
        const home = await subscribed(t, "home-feed", HOME);
        expect(t.feeds().at(-1).apps).toMatchObject([
            { app: "tokens", state: "querying" },
            { app: "chat", state: "querying" },
        ]);
        expect(home.read(1).map((r) => r.query?.service)).toEqual([TOKENS, CHAT]);
    });
});

describe("the installed list", () => {
    it("starts as tokens, is kept per user, and survives a reload", async () => {
        const t = setUp();
        const apps = async (id: string, action: "list" | "install" | "remove", app?: string) => {
            t.ask(HOME, id, action, app);
            return (await t.answer(id)) as { kind: string; apps?: string[]; message?: string };
        };
        expect((await apps("1", "list")).apps).toEqual(["tokens"]);
        expect((await apps("2", "install", "chat")).apps).toEqual(["tokens", "chat"]);
        // Again changes nothing.
        expect((await apps("3", "install", "chat")).apps).toEqual(["tokens", "chat"]);
        expect((await apps("4", "remove", "tokens")).apps).toEqual(["chat"]);
        expect((await apps("5", "list")).apps).toEqual(["chat"]);

        // What cannot be installed: not an account name; the service
        // whose event announces blocks.
        for (const [id, name] of [["6", "Not A Name"], ["7", "transact"], ["8", ""]]) {
            const refused = await apps(id, "install", name);
            expect(refused.kind).toBe("error");
        }
        expect((await apps("9", "list")).apps).toEqual(["chat"]);

        // Another user has their own list; alice's is as she left it.
        t.world.user = "bob";
        expect((await apps("10", "list")).apps).toEqual(["tokens"]);
        expect((await apps("11", "install", "chat")).apps).toEqual(["tokens", "chat"]);
        t.world.user = "alice";
        expect((await apps("12", "list")).apps).toEqual(["chat"]);

        // It is in the supervisor's own storage, so it is there after a
        // reload; removing the last app leaves an empty list, not the
        // first one again.
        expect(
            JSON.parse(localStorage.getItem("psibase.live-apps.installed.v1:alice")!),
        ).toEqual(["chat"]);
        expect((await apps("13", "remove", "chat")).apps).toEqual([]);
        expect((await apps("14", "list")).apps).toEqual([]);

        // Nobody signed in: there is no list.
        t.world.user = undefined;
        expect(await apps("15", "list")).toEqual({
            kind: "error",
            message: "Nobody is signed in",
        });
        // None of it opened a socket.
        expect(FakeSocket.all).toEqual([]);
    });
});

describe("each installed app", () => {
    it("goes installing -> loading plugin -> querying -> ready, on one socket, with its own token", async () => {
        const t = setUp();
        localStorage.setItem(
            "psibase.live-apps.installed.v1:alice",
            JSON.stringify(["tokens", "chat"]),
        );
        expect(FakeSocket.all).toEqual([]);
        t.ask(HOME, "feed", "subscribe");
        const socket = await t.socketNo(1);
        expect(socket.url).toMatch(/^wss?:\/\/x-events[.:].*\/subscribe$/);
        expect(socket.binaryType).toBe("arraybuffer");
        // Told at once, before anything is connected.
        expect(t.feeds().at(-1)).toMatchObject({
            connection: "connecting",
            signedIn: true,
            // The account's name, for the page to show.
            user: "alice",
            apps: [
                { app: "tokens", state: "installing" },
                { app: "chat", state: "installing" },
            ],
            notices: [],
        });
        expect(socket.sent).toEqual([]);
        expect(t.world.calls).toEqual([]);

        vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
        socket.onopen!();
        // First: the admission token and the block event, alone under number 0.
        expect(socket.sent.map(toHex)).toEqual([FIRST]);
        await run();
        // Then each app's query, with THAT app's token in the same message.
        expect(socket.read(1)).toEqual([
            {
                token: "SECRET-alice-tokens",
                unsubscribe: null,
                subscribe: null,
                query: {
                    sub: 1,
                    service: TOKENS,
                    target: "/graphql",
                    method: null,
                    contentType: null,
                    body: "{ wallet }",
                    mask: null,
                    kinds: null,
                },
            },
            {
                token: "SECRET-alice-chat",
                unsubscribe: null,
                subscribe: null,
                query: expect.objectContaining({ sub: 2, service: CHAT, body: "{ inbox }" }),
            },
        ]);
        // Every plugin call was made as the home page that asked.
        expect(t.world.turns.every((turn) => turn.origin === HOME)).toBe(true);
        expect(t.world.calls.map((c) => `${c.app}.${c.method}`)).toEqual([
            "tokens.query",
            "chat.query",
        ]);
        // The states the page saw on the way.
        expect(t.feeds().map((f) => `${f.connection} ${JSON.stringify(states(f))}`)).toEqual([
            'idle {"tokens":"installing"}',
            'idle {"tokens":"installing","chat":"installing"}',
            'connecting {"tokens":"installing","chat":"installing"}',
            'open {"tokens":"installing","chat":"installing"}',
            'open {"tokens":"loading plugin","chat":"installing"}',
            'open {"tokens":"querying","chat":"installing"}',
            'open {"tokens":"querying","chat":"loading plugin"}',
            'open {"tokens":"querying","chat":"querying"}',
        ]);

        // The answers: each plugin opens its own, and gives its card.
        say(socket, result(2, 40, 200, '{"data":"chat"}'));
        say(socket, result(1, 40, 200, '{"data":"tokens"}'));
        await run();
        const opened = t.world.calls.filter((c) => c.method === "open");
        expect(
            opened.map((c) => [c.app, new TextDecoder().decode(c.params[0] as Uint8Array), c.params[1]]),
        ).toEqual([
            ["chat", '{"data":"chat"}', 40],
            ["tokens", '{"data":"tokens"}', 40],
        ]);
        expect(t.feeds().at(-1)).toMatchObject({
            connection: "open",
            apps: [
                { app: "tokens", state: "ready", card: card(new Uint8Array([0])) },
                { app: "chat", state: "ready", card: card(new Uint8Array([0])) },
            ],
        });
        expect(t.feeds().at(-1).block).toBeUndefined();
        expect(t.feeds().at(-1).counters).toMatchObject({
            queries: 2,
            events: 0,
            blocks: 0,
            plugins: [
                { app: "tokens", loadMs: 3, calls: 3 },
                { app: "chat", loadMs: 3, calls: 3 },
            ],
        });
        // Still the one socket.
        expect(FakeSocket.all).toHaveLength(1);
    });

    it("is told once per block, after every app's events of it, with notices stamped", async () => {
        const t = setUp();
        localStorage.setItem(
            "psibase.live-apps.installed.v1:alice",
            JSON.stringify(["tokens", "chat"]),
        );
        const socket = await subscribed(t);
        say(socket, result(1, 40, 200, "{}"));
        say(socket, result(2, 40, 200, "{}"));
        await run();
        const before = t.posted.length;

        // Block 41: two events of tokens (and one of another service,
        // which its plugin is not given), one of chat, then the block.
        const T = 1_700_000_041_000;
        say(
            socket,
            events(41, 1, body(TOKENS, UI | 2n, 7), body(CHAT, UI | 2n, 9), body(TOKENS, UI | 4n, 8)),
        );
        say(socket, events(41, 2, body(CHAT, UI | 1n, 5)));
        say(socket, blockDone(41, T));
        // Block 42 has nothing for anybody but is announced.
        say(socket, blockDone(42, T + 1000));
        await run();

        const applied = t.world.calls.filter((c) => c.method === "apply");
        expect(applied.map((c) => [c.app, c.params[1], (c.params[2] as Uint8Array[]).length])).toEqual([
            ["tokens", 41, 2],
            ["chat", 41, 1],
        ]);
        // One message per block, each the whole picture.
        expect(t.posted.slice(before).every((p) => p.data.id === "feed")).toBe(true);
        expect(t.feeds().slice(-2)).toEqual([
            {
                connection: "open",
                signedIn: true,
                user: "alice",
                block: 41,
                time: T,
                apps: [
                    { app: "tokens", state: "ready", card: card(new Uint8Array([2])) },
                    { app: "chat", state: "ready", card: card(new Uint8Array([1])) },
                ],
                notices: [
                    { app: "tokens", title: "event 7 of block 41", text: "memo", link: "/", block: 41, time: T },
                    { app: "tokens", title: "event 8 of block 41", text: "memo", link: "/", block: 41, time: T },
                    { app: "chat", title: "event 5 of block 41", text: "memo", link: "/", block: 41, time: T },
                ],
                counters: expect.objectContaining({ events: 3, blocks: 2, queries: 2 }),
            },
            expect.objectContaining({ block: 42, time: T + 1000, notices: [] }),
        ]);
        expect(t.posted).toHaveLength(before + 2);
        // The counters count what crossed the socket.
        const { bytesSent, bytesReceived } = t.feeds().at(-1).counters;
        expect(bytesSent).toBe(socket.sent.reduce((n, b) => n + b.byteLength, 0));
        expect(bytesReceived).toBeGreaterThan(0);
    });

    it("holds events until their answer, and drops what is under an old number", async () => {
        const t = setUp();
        const socket = await subscribed(t);
        expect(socket.read(1)).toMatchObject([{ query: { sub: 1 } }]);

        // Before the answer: this subscription's events wait. Another
        // number's events, answer and gap are dropped for good.
        say(socket, events(41, 1, body(TOKENS, UI | 2n, 1)));
        say(socket, events(41, 9, body(TOKENS, UI | 2n, 2)));
        say(socket, result(9, 40, 200, "not this one"));
        say(socket, gap(9, 3));
        say(socket, blockDone(41, 1000));
        await run();
        expect(t.world.calls.map((c) => c.method)).toEqual(["query"]);
        expect(states(t.feeds().at(-1))).toEqual({ tokens: "querying" });

        // The answer, then an event that came after it: the held one is
        // applied first.
        say(socket, result(1, 40, 200, "{}"));
        say(socket, events(42, 1, body(TOKENS, UI | 2n, 3)));
        say(socket, blockDone(42, 2000));
        await run();
        expect(
            t.world.calls.slice(1).map((c) => (c.method === "apply" ? `apply ${c.params[1]}` : c.method)),
        ).toEqual(["open", "summary", "apply 41", "summary", "apply 42", "summary"]);
        const last = t.feeds().at(-1);
        expect(last).toMatchObject({
            block: 42,
            apps: [{ app: "tokens", state: "ready", card: card(new Uint8Array([2])) }],
        });
        // The notice of block 41 is given that block's time, which was seen.
        expect(last.notices.map((n: any) => [n.title, n.block, n.time])).toEqual([
            ["event 1 of block 41", 41, 1000],
            ["event 3 of block 42", 42, 2000],
        ]);
    });

    it("queries again under a new number after a gap, a reset, a restart and a query answered with an error (not a refusal: that is 403, below)", async () => {
        const t = setUp();
        const socket = await subscribed(t);
        let sub = 1;
        const ready = async () => {
            say(socket, result(sub, 40, 200, "{}"));
            await run();
            expect(states(t.feeds().at(-1))).toEqual({ tokens: "ready" });
        };
        /**
         * After `cause`: not ready, then asked again under the next
         * number, after a wait, or at once (`wait` 0) where nothing went
         * wrong and the node only took back what it had sent.
         */
        const asksAgain = async (cause: () => void, wait = 1000) => {
            const sent = socket.sent.length;
            cause();
            await run();
            expect(states(t.feeds().at(-1))).toEqual({ tokens: "querying" });
            if (wait) {
                // Not at once: after a wait.
                expect(socket.sent).toHaveLength(sent);
                await run(wait);
            }
            expect(socket.read(sent)).toMatchObject([
                { token: "SECRET-alice-tokens", query: { sub: sub + 1, service: TOKENS } },
            ]);
            // What still arrives under the old number is dropped.
            const calls = t.world.calls.length;
            say(socket, events(50, sub, body(TOKENS, UI | 2n, 1)));
            say(socket, result(sub, 50, 200, "{}"));
            await run();
            expect(t.world.calls).toHaveLength(calls);
            ++sub;
        };
        await ready();
        await asksAgain(() => say(socket, gap(sub, 30)));
        await ready();
        // A reset: asked again at once.
        await asksAgain(() => say(socket, reset(41)), 0);
        // A second reset before that query was answered: after a wait,
        // like a failure, so that resets cannot spin.
        await asksAgain(() => say(socket, reset(41)));
        await ready();
        // Ready since, so the next reset is again answered at once.
        await asksAgain(() => say(socket, reset(42)), 0);
        await ready();
        // An event that does not fit the view: the plugin says restart.
        await asksAgain(() => say(socket, events(41, sub, body(TOKENS, UI | 2n, 0xff))));
        await ready();
        // The plugin fails on an event.
        await asksAgain(() => say(socket, events(41, sub, body(TOKENS, UI | 2n, 0xee))));
        // The node answers the query with an error.
        await asksAgain(() => say(socket, result(sub, 41, 500, "no")), 2000);
        await ready();
        // All on the one socket; the card of the last good view stays.
        expect(FakeSocket.all).toHaveLength(1);
        expect(t.feeds().at(-1).apps[0].card).toEqual(card(new Uint8Array([0])));
    });

    it("gives up on an app whose query keeps failing, and leaves the others alone", async () => {
        const t = setUp();
        localStorage.setItem(
            "psibase.live-apps.installed.v1:alice",
            JSON.stringify(["tokens", "chat"]),
        );
        const socket = await subscribed(t);
        say(socket, result(2, 40, 200, "{}"));
        let sub = 1;
        for (let attempt = 0; attempt < 6; ++attempt) {
            say(socket, result(sub, 40, 500, "no"));
            await run(60_000);
            sub = socket
                .read()
                .reverse()
                .find((r) => r.query?.service === TOKENS)!.query!.sub;
        }
        expect(t.feeds().at(-1).apps).toMatchObject([
            {
                app: "tokens",
                state: "failed",
                error: {
                    code: "query-failed",
                    text: "The app's service did not answer its query.",
                    status: 500,
                },
            },
            { app: "chat", state: "ready" },
        ]);
        // The node is told to send no more of it.
        expect(toHex(socket.sent.at(-1)!)).toBe(PYTHON.unsubscribe);
    });

    /** Two apps, the second answered, and the first's query REFUSED (403) with `words`. */
    const refused = async (words: string) => {
        const t = setUp();
        localStorage.setItem(
            "psibase.live-apps.installed.v1:alice",
            JSON.stringify(["tokens", "chat"]),
        );
        const socket = await subscribed(t);
        say(socket, result(2, 40, 200, "{}"));
        await run();
        const sent = socket.sent.length;
        say(socket, result(1, 40, 403, words));
        await run();
        /** The queries sent since the refusal. */
        const asked = () => socket.read(sent).filter((r) => r.query);
        return { t, socket, sent, asked };
    };

    it("A QUERY THAT IS REFUSED (403) fails its app AT ONCE, in a sentence of its own, and leaves the others alone", async () => {
        const { t, socket, sent } = await refused("permission denied");
        expect(t.feeds().at(-1).apps).toMatchObject([
            {
                app: "tokens",
                state: "failed",
                error: {
                    code: "query-failed",
                    text: "The app's service refused its query.",
                    status: 403,
                },
            },
            { app: "chat", state: "ready" },
        ]);
        // The node is told to send no more of it, and that is all it is sent.
        expect(socket.sent.slice(sent).map(toHex)).toEqual([PYTHON.unsubscribe]);
    });

    it("and is NOT ASKED AGAIN BECAUSE TIME PASSED: ten minutes on nothing more was asked", async () => {
        const { asked } = await refused("permission denied");
        await run(600_000);
        expect(asked()).toEqual([]);
    });

    it("none of the words that came with the refusal are given to the page", async () => {
        const { t } = await refused("a page may not ask another app's host");
        expect(JSON.stringify(t.payloads())).not.toContain("may not ask");
    });

    it("the person's retry asks it again, once", async () => {
        const { t, asked } = await refused("permission denied");
        t.ask(HOME, "again", "retry", "tokens");
        await run();
        expect(asked()).toMatchObject([
            { token: "SECRET-alice-tokens", query: { service: TOKENS } },
        ]);
    });

    it("is failed: not allowed when its plugin refuses the home page", async () => {
        const t = setUp();
        localStorage.setItem(
            "psibase.live-apps.installed.v1:alice",
            JSON.stringify(["tokens", "chat", "nowhere"]),
        );
        t.world.plugins.chat.query = () => {
            throw new NotAllowed();
        };
        const socket = await subscribed(t);
        expect(t.feeds().at(-1).apps).toEqual([
            { app: "tokens", state: "querying" },
            { app: "chat", state: "failed", error: NOT_ALLOWED },
            { app: "nowhere", state: "failed", error: PLUGIN_ERROR },
        ]);
        // Nothing was sent for the refused app: no token, no query.
        expect(socket.read(1).map((r) => r.query?.service)).toEqual([TOKENS]);
        expect(socket.sent.map(toHex).join()).not.toContain(toHex(new TextEncoder().encode("SECRET-alice-chat")));

        // A plugin that refuses later (the user took the permission back).
        t.world.plugins.tokens.open = () => {
            throw new NotAllowed();
        };
        say(socket, result(1, 40, 200, "{}"));
        await run();
        expect(t.feeds().at(-1).apps[0]).toEqual({
            app: "tokens",
            state: "failed",
            error: NOT_ALLOWED,
        });
    });

    it("is not queried without the user's token for it", async () => {
        const t = setUp();
        // Alice never signed in to "mail" on this device: there is a token
        // for the home page and for tokens, and neither is used for it.
        localStorage.setItem(
            "psibase.live-apps.installed.v1:alice",
            JSON.stringify(["mail"]),
        );
        t.world.plugins.mail = plugin("{ mail }");
        const socket = await subscribed(t);
        expect(t.feeds().at(-1).apps).toEqual([
            {
                app: "mail",
                state: "failed",
                error: {
                    code: "sign-in-first",
                    text: "You have not signed in to this app on this device.",
                },
            },
        ]);
        expect(socket.sent.map(toHex)).toEqual([FIRST]);
        expect(t.world.calls).toEqual([]);
    });

    it("refuses what a plugin returns that is not a query, a view or a card", async () => {
        const t = setUp();
        t.world.plugins.tokens.query = () => ({ target: "https://evil.example/graphql", body: "{}" });
        let socket = await subscribed(t);
        expect(t.feeds().at(-1).apps[0]).toMatchObject({ state: "failed" });
        expect(socket.sent).toHaveLength(1);

        // A card whose link leaves the app.
        t.world.plugins.tokens = plugin("{ wallet }");
        t.world.plugins.tokens.summary = () => ({ title: "x", lines: [], link: "//evil.example/" });
        vi.useRealTimers();
        socket = await subscribed(t, "feed2");
        say(socket, result(socket.read(1)[0].query!.sub, 40, 200, "{}"));
        await run();
        const app = t.feeds().at(-1).apps[0];
        expect(app.state).not.toBe("ready");
        expect(app.card).toBeUndefined();
    });
});

describe("what a plugin cannot do", () => {
    it("tells the page fixed words for a failure, never the plugin's own", async () => {
        const t = setUp();
        const quiet = vi.spyOn(console, "error").mockImplementation(() => {});
        vi.spyOn(console, "warn").mockImplementation(() => {});
        t.world.plugins.tokens.query = () => {
            throw new Error("PLUGIN-TEXT from before any check");
        };
        const socket = await subscribed(t);
        expect(t.feeds().at(-1).apps).toEqual([
            { app: "tokens", state: "failed", error: PLUGIN_ERROR },
        ]);
        // The plugin's words are in the console, for whoever debugs it.
        expect(quiet.mock.calls.flat().join(" ")).toContain("PLUGIN-TEXT");

        // The same when it fails on events, again and again.
        t.world.plugins.tokens = plugin("{ wallet }");
        t.world.plugins.tokens.apply = () => {
            throw { name: "ComponentError", message: "PLUGIN-TEXT", payload: { code: 7, message: "PLUGIN-TEXT in a payload", producer: { service: "tokens", plugin: "plugin" } } };
        };
        t.ask(HOME, "r", "retry", "tokens");
        for (let round = 0; round < 7; ++round) {
            await run(60_000);
            const sub = socket.read().reverse().find((r) => r.query)!.query!.sub;
            say(socket, result(sub, 40, 200, "{}"));
            say(socket, events(41 + round, sub, body(TOKENS, UI | 2n, 1)));
            await run();
        }
        for (const { data } of t.posted) expect(JSON.stringify(data)).not.toContain("PLUGIN-TEXT");
        // Every error the page was sent is a known code with its fixed text.
        const errors = t.feeds().flatMap((f) => f.apps.map((a: any) => a.error).filter(Boolean));
        expect(errors.length).toBeGreaterThan(0);
        for (const error of errors) expect(error).toEqual(PLUGIN_ERROR);
    });

    it("send the node a query it would refuse: the app fails alone and the socket is not risked", async () => {
        const wallet = { target: "/graphql", body: "{ wallet }" };
        const refusedQueries = [
            { ...wallet, kinds: 4 },
            { ...wallet, kinds: 0 },
            { ...wallet, kinds: 1.5 },
            { ...wallet, kinds: 259 },
            { ...wallet, kinds: "1" },
            { ...wallet, mask: 1n << 56n },
            { ...wallet, mask: -1n },
            { ...wallet, mask: 5 },
            { ...wallet, target: "/" + "a".repeat(2048) },
            { ...wallet, body: "q".repeat(64 * 1024 + 1) },
            { ...wallet, target: "graphql" },
            { ...wallet, target: "/gra phql" },
            { ...wallet, target: "/\t/evil.example" },
        ];
        for (const [n, query] of refusedQueries.entries()) {
            vi.useRealTimers();
            const t = setUp();
            vi.spyOn(console, "error").mockImplementation(() => {});
            localStorage.setItem(
                "psibase.live-apps.installed.v1:alice",
                JSON.stringify(["tokens", "chat"]),
            );
            t.world.plugins.tokens.query = () => query;
            const socket = await subscribed(t, `feed${n}`);
            expect(t.feeds().at(-1).apps, JSON.stringify(query, (_k, v) => (typeof v === "bigint" ? `${v}n` : v)).slice(0, 80)).toEqual([
                { app: "tokens", state: "failed", error: PLUGIN_ERROR },
                { app: "chat", state: "querying" },
            ]);
            // Only chat's query went out; the socket is as it was.
            expect(socket.read(1).map((r) => r.query?.service)).toEqual([CHAT]);
            expect(socket.closed).toBe(false);
        }
        // What is within bounds is sent as it is.
        vi.useRealTimers();
        const t = setUp();
        t.world.plugins.tokens.query = () => ({ ...wallet, kinds: 3, mask: (1n << 56n) - 1n });
        const socket = await subscribed(t, "ok");
        expect(socket.read(1)).toMatchObject([
            { query: { service: TOKENS, kinds: 3, mask: (1n << 56n) - 1n } },
        ]);
    });

    it("give a link that a browser would read as another site", async () => {
        for (const link of ["/\t/evil.example", "/\n/evil.example", "/a b", "/\r", "/x\u007f", "/\\evil", "//evil.example", "https://evil.example/", " /", ""]) {
            vi.useRealTimers();
            const t = setUp();
            vi.spyOn(console, "error").mockImplementation(() => {});
            vi.spyOn(console, "warn").mockImplementation(() => {});
            t.world.plugins.tokens.summary = () => ({ title: "x", lines: [], link });
            const socket = await subscribed(t, "feed" + link.length + link.charCodeAt(1));
            say(socket, result(socket.read(1)[0].query!.sub, 40, 200, "{}"));
            await run();
            const app = t.feeds().at(-1).apps[0];
            expect(app.state, JSON.stringify(link)).not.toBe("ready");
            expect(app.card).toBeUndefined();
        }
    });
});

describe("one app at a time", () => {
    it("drops what waited in the queue under a number that was replaced, without a turn", async () => {
        const t = setUp();
        vi.spyOn(console, "warn").mockImplementation(() => {});
        const socket = await subscribed(t);
        say(socket, result(1, 40, 200, "{}"));
        await run();
        const calls = t.world.calls.length;
        const turns = t.world.turns.length;
        // Two blocks of events: the first is given a turn (which waits for
        // the plugins), the second waits in the queue behind it. Then the
        // node says events were lost: the subscription is replaced.
        say(socket, events(41, 1, body(TOKENS, UI | 2n, 1)));
        say(socket, events(42, 1, body(TOKENS, UI | 2n, 2)));
        say(socket, gap(1, 30));
        await run();
        // Neither was applied, and the one in the queue cost no turn.
        expect(t.world.calls).toHaveLength(calls);
        expect(t.world.turns).toHaveLength(turns + 1);
        // The app is asked again and starts from a clean view.
        await run(1000);
        expect(socket.read().at(-1)).toMatchObject({ query: { sub: 2, service: TOKENS } });
        say(socket, events(43, 2, body(TOKENS, UI | 2n, 3)));
        await run();
        expect(t.world.calls.filter((c) => c.method === "apply")).toEqual([]);
        say(socket, result(2, 42, 200, "{}"));
        await run();
        expect(t.world.calls.slice(calls).map((c) => c.method)).toEqual([
            "query",
            "open",
            "summary",
            "apply",
            "summary",
        ]);
    });

    it("starts one app again at the page's word, and leaves the others and the socket alone", async () => {
        const t = setUp();
        localStorage.setItem(
            "psibase.live-apps.installed.v1:alice",
            JSON.stringify(["mail", "chat"]),
        );
        // No session for mail yet.
        t.world.plugins.mail = plugin("{ mail }");
        const socket = await subscribed(t);
        say(socket, result(1, 40, 200, "{}"));
        await run();
        expect(states(t.feeds().at(-1))).toEqual({ mail: "failed", chat: "ready" });
        const sent = socket.sent.length;
        const chatCalls = () => t.world.calls.filter((c) => c.app === "chat").length;
        const before = chatCalls();

        // The user signs in to mail elsewhere; the page asks for it again.
        SESSION_TOKENS["mail:alice"] = "SECRET-alice-mail";
        t.ask(HOME, "again", "retry", "mail");
        await run();
        expect(t.posted.find((p) => p.data.id === "again")!.data.payload).toEqual({
            kind: "apps",
            apps: ["mail", "chat"],
        });
        // One new message on the same socket: mail's query, under a new number.
        expect(socket.read(sent)).toMatchObject([
            { token: "SECRET-alice-mail", query: { sub: 2, body: "{ mail }" } },
        ]);
        expect(FakeSocket.all).toHaveLength(1);
        expect(chatCalls()).toBe(before);
        expect(states(t.feeds().at(-1))).toEqual({ mail: "querying", chat: "ready" });
        say(socket, result(2, 41, 200, "{}"));
        await run();
        expect(states(t.feeds().at(-1))).toEqual({ mail: "ready", chat: "ready" });
        delete SESSION_TOKENS["mail:alice"];

        // Not for a page that has no access, and not an app that is not installed.
        t.ask("https://tokens.psibase.localhost", "no", "retry", "chat");
        t.ask(HOME, "none", "retry", "nowhere");
        await run();
        expect(t.posted.find((p) => p.data.id === "no")!.data.payload).toEqual({ kind: "not-granted" });
        expect(socket.sent).toHaveLength(sent + 1);
    });
});

// THE NODE DOES NOT TAKE THE TOKEN THAT CAME WITH AN APP'S QUERY. It applies nothing of that message, keeps the socket
// open and answers the query under its own number with 401. (The node is stood in for: the status is written out as
// it sends it. A service's own 401 for a token the node took reads the same here, and is treated the same.)
describe("an app whose token the node does not take (its query is answered 401 under its number)", () => {
    const SIGN_IN_FIRST = {
        code: "sign-in-first",
        text: "You have not signed in to this app on this device.",
    };
    const notTaken = (sub: number) => result(sub, 41, 401, "invalid_token");
    /** tokens (number 1) still being queried and chat (number 2) ready, on one open socket. */
    const two = async () => {
        const t = setUp();
        localStorage.setItem(
            "psibase.live-apps.installed.v1:alice",
            JSON.stringify(["tokens", "chat"]),
        );
        const socket = await subscribed(t);
        say(socket, result(2, 40, 200, "{}"));
        await run();
        expect(states(t.feeds().at(-1))).toEqual({ tokens: "querying", chat: "ready" });
        return { t, socket };
    };
    /** The number tokens' query was last sent under. */
    const current = (socket: FakeSocket) =>
        socket
            .read()
            .reverse()
            .find((r) => r.query?.service === TOKENS)!.query!.sub;
    afterEach(() => {
        SESSION_TOKENS["tokens:alice"] = "SECRET-alice-tokens";
    });

    it("at the first: its number is dropped and it is asked again AT ONCE, under a new number, with the token ONE new turn finds; no timer is set, and the other app and the socket are not touched", async () => {
        const { t, socket } = await two();
        const sent = socket.sent.length;
        const told = t.posted.length;
        const timers = vi.getTimerCount();
        const turns = t.world.turns.length;
        const chatCalls = () => t.world.calls.filter((c) => c.app === "chat").length;
        const before = chatCalls();
        // The person signed in to the app again meanwhile: another token is kept for it now.
        SESSION_TOKENS["tokens:alice"] = "SECRET-alice-tokens-2";
        say(socket, notTaken(1));
        await run();
        expect(socket.read(sent)).toEqual([
            {
                token: "SECRET-alice-tokens-2",
                unsubscribe: null,
                subscribe: null,
                query: expect.objectContaining({ sub: 3, service: TOKENS, body: "{ wallet }" }),
            },
        ]);
        expect(vi.getTimerCount()).toBe(timers);
        expect(t.world.turns.slice(turns)).toEqual([{ origin: HOME, app: "tokens" }]);
        expect(t.feeds(told).map(states)).toEqual([
            { tokens: "installing", chat: "ready" },
            { tokens: "loading plugin", chat: "ready" },
            { tokens: "querying", chat: "ready" },
        ]);
        // What still arrives under the number the node refused is dropped.
        const calls = t.world.calls.length;
        say(socket, result(1, 42, 200, "{}"));
        await run();
        expect(t.world.calls).toHaveLength(calls);
        // The node takes the new one: ready, as after any answer.
        say(socket, result(3, 42, 200, "{}"));
        await run();
        expect(states(t.feeds().at(-1))).toEqual({ tokens: "ready", chat: "ready" });
        expect(chatCalls()).toBe(before);
        expect(FakeSocket.all).toHaveLength(1);
        expect(socket.closed).toBe(false);
    });

    it("is not counted against the app: the five failures in a row an app is given are still all its own afterwards", async () => {
        const { t, socket } = await two();
        say(socket, notTaken(1));
        await run(60_000);
        // Five answers that are failures, each asked again after its wait: still being queried.
        for (let failure = 0; failure < 5; ++failure) {
            say(socket, result(current(socket), 42, 500, "no"));
            await run(60_000);
        }
        expect(states(t.feeds().at(-1))).toEqual({ tokens: "querying", chat: "ready" });
        // The sixth is one too many.
        say(socket, result(current(socket), 42, 500, "no"));
        await run(60_000);
        expect(t.feeds().at(-1).apps).toMatchObject([
            { app: "tokens", state: "failed", error: { code: "query-failed", status: 500 } },
            { app: "chat", state: "ready" },
        ]);
    });

    it("at the second in a row it is ended: failed, in the words for an app that is not signed in to, and ONE message goes out, the node being told to send no more of it (a refused query replaced nothing there): no query with it, and nothing a minute on; the other app stays ready on the one socket", async () => {
        const { t, socket } = await two();
        say(socket, notTaken(1));
        await run();
        const sent = socket.sent.length;
        const timers = vi.getTimerCount();
        say(socket, notTaken(3));
        await run();
        expect(t.feeds().at(-1).apps).toMatchObject([
            { app: "tokens", state: "failed" },
            { app: "chat", state: "ready" },
        ]);
        expect(t.feeds().at(-1).apps[0].error).toEqual(SIGN_IN_FIRST);
        expect(vi.getTimerCount()).toBe(timers);
        await run(60_000);
        // Byte for byte the `unsubscribe` of that app alone: no token, no query.
        expect(socket.sent.slice(sent).map(toHex)).toEqual([PYTHON.unsubscribe]);
        expect(states(t.feeds().at(-1))).toEqual({ tokens: "failed", chat: "ready" });
        expect(FakeSocket.all).toHaveLength(1);
        expect(socket.closed).toBe(false);
    });

    it("the page's word (`retry`) starts an ended app again, and it is again asked once more before it is ended: two queries for a press, never a third", async () => {
        const { t, socket } = await two();
        say(socket, notTaken(1));
        await run();
        say(socket, notTaken(3));
        await run();
        expect(states(t.feeds().at(-1))).toEqual({ tokens: "failed", chat: "ready" });
        const sent = socket.sent.length;

        t.ask(HOME, "again", "retry", "tokens");
        await run();
        expect(socket.read(sent)).toMatchObject([
            { token: "SECRET-alice-tokens", query: { sub: 4, service: TOKENS } },
        ]);
        say(socket, notTaken(4));
        await run();
        expect(socket.read(sent)).toMatchObject([
            { token: "SECRET-alice-tokens", query: { sub: 4, service: TOKENS } },
            { token: "SECRET-alice-tokens", query: { sub: 5, service: TOKENS } },
        ]);
        expect(states(t.feeds().at(-1))).toEqual({ tokens: "querying", chat: "ready" });
        say(socket, notTaken(5));
        await run(60_000);
        expect(socket.read(sent).filter((r) => r.query)).toHaveLength(2);
        expect(socket.sent.slice(sent + 2).map(toHex)).toEqual([PYTHON.unsubscribe]);
        expect(t.feeds().at(-1).apps[0]).toMatchObject({ app: "tokens", state: "failed", error: SIGN_IN_FIRST });
    });

    it("an answer the node GAVE in between (200) makes the next one a first again: asked once more, not ended", async () => {
        const { t, socket } = await two();
        say(socket, notTaken(1));
        await run();
        say(socket, result(3, 42, 200, "{}"));
        await run();
        expect(states(t.feeds().at(-1))).toEqual({ tokens: "ready", chat: "ready" });
        // Later the node could not send what followed: asked again, after a wait, under number 4.
        say(socket, gap(3, 30));
        await run(1000);
        expect(current(socket)).toBe(4);
        const sent = socket.sent.length;
        say(socket, notTaken(4));
        await run();
        expect(socket.read(sent)).toMatchObject([
            { token: "SECRET-alice-tokens", query: { sub: 5, service: TOKENS } },
        ]);
        expect(states(t.feeds().at(-1))).toEqual({ tokens: "querying", chat: "ready" });
    });

    it("is read by the STATUS alone: a 401 in other words (a service's own) is the same act; the node's word under another status is an ordinary failure, asked again after its wait", async () => {
        const { t, socket } = await two();
        const sent = socket.sent.length;
        say(socket, result(1, 41, 401, "the service's own words"));
        await run();
        expect(socket.read(sent)).toMatchObject([{ query: { sub: 3, service: TOKENS } }]);
        // Not by the words: this is no second refusal of a token, though one came before it.
        say(socket, result(3, 41, 500, "invalid_token"));
        await run();
        expect(socket.read(sent)).toHaveLength(1);
        expect(states(t.feeds().at(-1))).toEqual({ tokens: "querying", chat: "ready" });
        await run(1000);
        expect(socket.read(sent)).toMatchObject([
            { query: { sub: 3, service: TOKENS } },
            { token: "SECRET-alice-tokens", query: { sub: 4, service: TOKENS } },
        ]);
    });

    it("when the ONE new turn finds no token for the app any more, nothing is sent: it is ended at once, in the same words", async () => {
        const { t, socket } = await two();
        const sent = socket.sent.length;
        delete SESSION_TOKENS["tokens:alice"];
        say(socket, notTaken(1));
        await run();
        expect(t.feeds().at(-1).apps).toMatchObject([
            { app: "tokens", state: "failed" },
            { app: "chat", state: "ready" },
        ]);
        expect(t.feeds().at(-1).apps[0].error).toEqual(SIGN_IN_FIRST);
        await run(60_000);
        expect(socket.read(sent)).toEqual([]);
    });

    // (This one holds what was there before: it is red only with its fault planted.)
    it("the socket by itself sends NO query without a token: asked to, it says so and nothing goes out; with one, the token and the query are ONE message", async () => {
        FakeSocket.all = [];
        vi.stubGlobal("WebSocket", FakeSocket);
        const socket = createLiveSocket(
            await liveCodec(),
            accountNumber,
            { state: () => undefined, message: () => undefined },
            () => ADMISSION,
        );
        socket.open();
        const wire = FakeSocket.all[0];
        wire.onopen!();
        expect(wire.sent.map(toHex)).toEqual([FIRST]);
        const request = { target: "/graphql", body: "{ wallet }" };
        expect(socket.query("tokens", "", 1, request)).toBe(false);
        expect(wire.sent).toHaveLength(1);
        expect(socket.query("tokens", "SECRET-alice-tokens", 1, request)).toBe(true);
        expect(wire.read(1)).toMatchObject([
            {
                token: "SECRET-alice-tokens",
                unsubscribe: null,
                subscribe: null,
                query: { sub: 1, service: TOKENS },
            },
        ]);
        socket.close();
    });
});

describe("the signed-in user", () => {
    it("is looked at on every block, without a plugin turn: another user closes the socket before anything is applied or told", async () => {
        const t = setUp();
        localStorage.setItem("fake.current-user", "alice");
        const socket = await subscribed(t);
        say(socket, result(1, 40, 200, "{}"));
        say(socket, events(41, 1, body(TOKENS, UI | 2n, 7)));
        say(socket, blockDone(41, 1000));
        await run();
        expect(t.feeds().at(-1)).toMatchObject({ user: "alice", block: 41 });
        expect(t.feeds().at(-1).notices).toHaveLength(1);

        // Idle blocks: no plugin turn is spent on looking.
        const turns = t.world.turns.length;
        say(socket, blockDone(42, 2000));
        say(socket, blockDone(43, 3000));
        await run();
        expect(t.world.turns).toHaveLength(turns);
        expect(t.feeds().at(-1)).toMatchObject({ user: "alice", block: 43 });

        // Bob signs in in another tab. Events of alice's are on their way,
        // and then the next block is announced.
        t.world.user = "bob";
        localStorage.setItem("fake.current-user", "bob");
        const told = t.posted.length;
        const calls = t.world.calls.length;
        say(socket, blockDone(44, 4000));
        // At once: the socket is closed first.
        expect(socket.closed).toBe(true);
        expect(socket.onmessage).toBeNull();
        await run();
        // Block 44 was not told as alice's, and nothing of hers was applied.
        expect(t.feeds(0).filter((f) => f.block === 44)).toEqual([]);
        expect(t.world.calls.slice(calls).filter((c) => c.method === "apply")).toEqual([]);
        // What the page is told from here on is bob's, from the start:
        // no card, no notice of alice's.
        vi.useRealTimers();
        const second = await t.socketNo(2);
        const after = t.posted.slice(told).map((p) => p.data.payload.feed);
        expect(after.length).toBeGreaterThan(0);
        for (const feed of after) {
            expect(feed.user).toBe("bob");
            expect(feed.notices).toEqual([]);
            expect(feed.apps.every((a: any) => a.card === undefined)).toBe(true);
        }
        second.onopen!();
        await vi.waitFor(() =>
            expect(second.read(1)).toMatchObject([{ token: "SECRET-bob-tokens" }]),
        );
    });

    it("signing out is noticed the same way", async () => {
        const t = setUp();
        localStorage.setItem("fake.current-user", "alice");
        const socket = await subscribed(t);
        say(socket, result(1, 40, 200, "{}"));
        await run();
        t.world.user = undefined;
        localStorage.removeItem("fake.current-user");
        say(socket, blockDone(41, 1000));
        expect(socket.closed).toBe(true);
        vi.useRealTimers();
        await vi.waitFor(() =>
            expect(t.feeds().at(-1)).toEqual(
                expect.objectContaining({ signedIn: false, apps: [], connection: "idle" }),
            ),
        );
        expect(t.feeds().at(-1).user).toBeUndefined();
        expect(FakeSocket.all).toHaveLength(1);
    });
});

describe("the connection", () => {
    it("to a node with no place for it: what was answered stays shown, it is not live, and it is asked again much later", async () => {
        const t = setUp();
        const first = await subscribed(t);
        // The node answers the query, subscribes the socket to nothing,
        // and closes it saying why.
        say(first, result(1, 40, 200, "{}"));
        await run();
        expect(states(t.feeds().at(-1))).toEqual({ tokens: "ready" });
        const card = t.feeds().at(-1).apps[0].card;
        first.onclose!({ code: 1013 });
        await run();
        expect(first.closed).toBe(true);
        expect(t.feeds().at(-1)).toMatchObject({
            connection: "full",
            apps: [{ app: "tokens", state: "ready", card }],
        });
        // Not after a second, as when it is lost: after half a minute or more.
        await run(29_000);
        expect(FakeSocket.all).toHaveLength(1);
        await run(31_000);
        expect(FakeSocket.all).toHaveLength(2);
        const second = FakeSocket.all[1];
        second.onopen!();
        await run();
        expect(second.read(1)).toMatchObject([
            { token: "SECRET-alice-tokens", query: { sub: 2, service: TOKENS } },
        ]);
        // For the page it is not live for as long as the node sends nothing.
        expect(t.feeds().at(-1).connection).toBe("full");
        say(second, result(2, 90, 200, "{}"));
        await run();
        expect(t.feeds().at(-1)).toMatchObject({
            connection: "full",
            apps: [{ app: "tokens", state: "ready" }],
        });
        second.onclose!({ code: 1013 });
        await run();
        expect(t.feeds().at(-1).connection).toBe("full");
        // A place is free: the node answers the plain subscription.
        await run(60_000);
        const third = FakeSocket.all[2];
        third.onopen!();
        await run();
        expect(t.feeds().at(-1).connection).toBe("full");
        say(third, takenAsSubscriber(120));
        await run();
        expect(t.feeds().at(-1).connection).toBe("open");
        // And from then on a loss is a loss.
        say(third, result(3, 120, 200, "{}"));
        await run();
        third.onclose!();
        await run();
        expect(t.feeds().at(-1)).toMatchObject({
            connection: "lost",
            apps: [{ app: "tokens", state: "installing" }],
        });
    });

    it("is made again when lost, and every app is queried again", async () => {
        const t = setUp();
        const first = await subscribed(t);
        say(first, result(1, 40, 200, "{}"));
        await run();
        first.onclose!();
        await run();
        expect(first.closed).toBe(true);
        expect(t.feeds().at(-1)).toMatchObject({
            connection: "lost",
            apps: [{ app: "tokens", state: "installing" }],
        });
        await run(1000);
        expect(FakeSocket.all).toHaveLength(2);
        const second = FakeSocket.all[1];
        second.onopen!();
        await run();
        expect(second.sent.map(toHex)[0]).toBe(FIRST);
        expect(second.read(1)).toMatchObject([
            { token: "SECRET-alice-tokens", query: { sub: 2, service: TOKENS } },
        ]);
        // What the first socket still says is not listened to.
        expect(first.onmessage).toBeNull();
        // Bytes that are not a message, or text: the socket is given up.
        second.onmessage!({ data: "{}" });
        expect(second.closed).toBe(true);
    });

    it("that the node closed because the chain goes on from another branch (1012) is made again AT ONCE: the page is never told `lost`, what an app showed stays shown, and every app is asked again on the new socket", async () => {
        const t = setUp();
        const first = await subscribed(t);
        // The node said the socket is subscribed, and answered the app's query.
        say(first, takenAsSubscriber(40));
        say(first, result(1, 40, 200, "{}"));
        await run();
        const before = t.posted.length;
        first.onclose!({ code: 1012 });
        await run();
        // No time has passed.
        expect(FakeSocket.all).toHaveLength(2);
        expect(t.feeds(before).map((feed) => feed.connection)).not.toContain("lost");
        expect(t.feeds().at(-1)).toMatchObject({
            connection: "connecting",
            apps: [{ app: "tokens", state: "ready", card: card(new Uint8Array([0])) }],
        });
        const second = FakeSocket.all[1];
        second.onopen!();
        await run();
        // (After the first message, which is the socket's own.)
        expect(second.read(1)).toMatchObject([
            { token: "SECRET-alice-tokens", query: { sub: 2, service: TOKENS } },
        ]);
    });

    it("is not made for nobody, and starts over for another user", async () => {
        const t = setUp();
        t.world.user = undefined;
        t.ask(HOME, "feed", "subscribe");
        expect((await t.answer("feed")).feed).toMatchObject({
            connection: "idle",
            signedIn: false,
            apps: [],
        });
        expect(FakeSocket.all).toEqual([]);

        // Alice signs in and the page asks again.
        t.world.user = "alice";
        const first = await subscribed(t, "feed2");
        say(first, result(1, 40, 200, "{}"));
        await run();
        // Bob signs in at the home page: the next turn with a plugin finds
        // him, and nothing of alice's view is continued or shown.
        t.world.user = "bob";
        const applies = () => t.world.calls.filter((c) => c.method === "apply").length;
        say(first, events(41, 1, body(TOKENS, UI | 2n, 1)));
        await run();
        expect(applies()).toBe(0);
        expect(first.closed).toBe(true);
        vi.useRealTimers();
        const second = await t.socketNo(2);
        second.onopen!();
        await vi.waitFor(() =>
            expect(second.read(1)).toMatchObject([
                { token: "SECRET-bob-tokens", query: { service: TOKENS } },
            ]),
        );
        expect(t.feeds().at(-1).apps[0].card).toBeUndefined();
    });

    it("stops when the page says so", async () => {
        const t = setUp();
        const socket = await subscribed(t);
        t.ask(HOME, "other", "stop");
        await run();
        expect(socket.closed).toBe(false);
        t.ask(HOME, "feed", "stop");
        await run();
        expect(socket.closed).toBe(true);
        const told = t.posted.length;
        await run(60_000);
        expect(FakeSocket.all).toHaveLength(1);
        expect(t.posted).toHaveLength(told);
    });

    // THE NODE NO LONGER TAKES THE TOKEN THE SOCKET SAID: it closes the socket with a code of its own. Made again
    // with the same token, the socket would be closed the same way, round and round. (The node is stood in for:
    // the number is written out as it sends it.)
    describe("that the node closed because it no longer takes the token the socket said (4401)", () => {
        const ENDED = { code: 4401 };
        /** In real time: a feed that begins again loads its modules in turns of their own. */
        const really = (ms: number) => {
            vi.useRealTimers();
            return new Promise((r) => setTimeout(r, ms));
        };

        it("the page is told `lost` as for any loss, and NO connection is made with that token again: not by a timer, and not by starting over (ONE new turn reads what the socket is admitted with now: the same). A minute on, the one socket", async () => {
            const t = setUp();
            const first = await subscribed(t);
            say(first, result(1, 40, 200, "{}"));
            await run();
            const before = t.world.turns.length;
            first.onclose!(ENDED);
            await run();
            expect(first.closed).toBe(true);
            expect(t.feeds().at(-1)).toMatchObject({
                connection: "lost",
                apps: [{ app: "tokens", state: "installing" }],
            });
            await run(60_000);
            await really(100);
            expect(FakeSocket.all).toHaveLength(1);
            expect(t.world.turns.slice(before)).toEqual([{ origin: HOME, app: undefined }]);
            expect(t.feeds().at(-1).connection).toBe("lost");
        });

        it("with NO token there any more, nothing is begun either: the feed stays `lost` with no socket", async () => {
            const t = setUp();
            const first = await subscribed(t);
            say(first, result(1, 40, 200, "{}"));
            await run();
            t.world.admission = undefined;
            first.onclose!(ENDED);
            await run(60_000);
            await really(100);
            expect(FakeSocket.all).toHaveLength(1);
            expect(t.feeds().at(-1).connection).toBe("lost");
        });

        it("with ANOTHER token there (the person signed in again meanwhile) the feed begins again with it, from that ONE turn: a new socket admitted with the new token, and every app queried again", async () => {
            const t = setUp();
            const first = await subscribed(t);
            say(first, result(1, 40, 200, "{}"));
            await run();
            t.world.admission = "SECRET-admission-2";
            const before = t.world.turns.length;
            first.onclose!(ENDED);
            vi.useRealTimers();
            const second = await t.socketNo(2);
            second.onopen!();
            await vi.waitFor(() =>
                expect(second.read(1)).toMatchObject([
                    { token: "SECRET-alice-tokens", query: { service: TOKENS } },
                ]),
            );
            expect(second.read(0)[0]).toMatchObject({ token: "SECRET-admission-2" });
            // Who is signed in and what the socket is admitted with were read ONCE: the start-over made no turn of its own for them.
            expect(t.world.turns.slice(before).filter((turn) => turn.app === undefined)).toHaveLength(1);
        });

        /** The socket by itself, open, admitted with whatever `token.now` is (none: as nobody); what it tells is written down. */
        const alone = async (first: string | undefined = "first") => {
            FakeSocket.all = [];
            vi.stubGlobal("WebSocket", FakeSocket);
            vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
            const token = { now: first };
            const told = { states: [] as string[], refused: 0 };
            const socket = createLiveSocket(
                await liveCodec(),
                accountNumber,
                {
                    state: (state) => void told.states.push(state),
                    message: () => undefined,
                    refused: () => void (told.refused += 1),
                },
                () => token.now,
            );
            socket.open();
            FakeSocket.all[0].onopen!();
            return { socket, token, told };
        };

        it("the socket by itself tells `lost` and, ONCE, that the token was refused; and sets no timer: a minute on, the one socket. Any other close is made again after a second, and says nothing of the token", async () => {
            const s = await alone();
            FakeSocket.all[0].onclose!(ENDED);
            expect(s.told).toEqual({ states: ["connecting", "open", "lost"], refused: 1 });
            expect(vi.getTimerCount()).toBe(0);
            await run(60_000);
            expect(FakeSocket.all).toHaveLength(1);
            expect(s.told.refused).toBe(1);

            const other = await alone();
            FakeSocket.all[0].onclose!({ code: 1006 });
            expect(other.told).toEqual({ states: ["connecting", "open", "lost"], refused: 0 });
            await run(1000);
            expect(FakeSocket.all).toHaveLength(2);
        });

        it("asked to open again, the socket connects nothing while it would say the refused token (none after none is the same); with another token it connects, and says that one", async () => {
            const s = await alone();
            FakeSocket.all[0].onclose!(ENDED);
            s.socket.open();
            await run(60_000);
            expect(FakeSocket.all).toHaveLength(1);
            s.token.now = "second";
            s.socket.open();
            expect(FakeSocket.all).toHaveLength(2);
            FakeSocket.all[1].onopen!();
            expect(FakeSocket.all[1].read(0)[0]).toMatchObject({ token: "second" });

            // Admitted as nobody, and refused: not opened again as nobody.
            const nobody = await alone(undefined);
            FakeSocket.all[0].onclose!(ENDED);
            nobody.socket.open();
            await run(60_000);
            expect(FakeSocket.all).toHaveLength(1);
            expect(nobody.told.refused).toBe(1);

            // WHAT WAS REFUSED IS THE TOKEN THE CONNECTION SAID, not the one there is when it closes.
            const late = await alone();
            late.token.now = "second";
            FakeSocket.all[0].onclose!(ENDED);
            late.socket.open();
            expect(FakeSocket.all).toHaveLength(2);
        });

        it("a page that STOPPED the feed while that one turn was under way is begun nothing for, though another token is there", async () => {
            const t = setUp();
            const first = await subscribed(t);
            say(first, result(1, 40, 200, "{}"));
            await run();
            t.world.admission = "SECRET-admission-2";
            let release!: () => void;
            t.world.gate = new Promise<void>((resolve) => (release = resolve));
            first.onclose!(ENDED);
            t.ask(HOME, "feed", "stop");
            await run();
            const told = t.posted.length;
            release();
            t.world.gate = undefined;
            await run(60_000);
            await really(100);
            expect(FakeSocket.all).toHaveLength(1);
            expect(t.posted).toHaveLength(told);
        });

        it("that one turn FAILING changes nothing: the page is told no error, and the feed stays `lost` with no socket", async () => {
            const t = setUp();
            const first = await subscribed(t);
            say(first, result(1, 40, 200, "{}"));
            await run();
            t.world.admission = "SECRET-admission-2";
            const fails = Promise.reject<void>(new Error("no turn now"));
            fails.catch(() => undefined);
            t.world.gate = fails;
            first.onclose!(ENDED);
            await run(60_000);
            await really(100);
            expect(FakeSocket.all).toHaveLength(1);
            expect(t.payloads().filter((payload) => payload.kind !== "feed")).toEqual([]);
            expect(t.feeds().at(-1).connection).toBe("lost");
        });
    });
});

describe("what the page is sent", () => {
    it("never holds a credential, an answer or an event, and goes to the home page's origin only", async () => {
        const t = setUp();
        localStorage.setItem(
            "psibase.live-apps.installed.v1:alice",
            JSON.stringify(["tokens", "chat"]),
        );
        const socket = await subscribed(t);
        say(socket, result(1, 40, 200, '{"data":"ANSWER-BODY"}'));
        say(socket, result(2, 40, 500, "ANSWER-BODY"));
        // "EVENT" as an event's data.
        say(socket, events(41, 1, body(TOKENS, UI | 2n, 0x45, 0x56, 0x45, 0x4e, 0x54)));
        say(socket, blockDone(41, 1000));
        await run(1000);
        t.ask(HOME, "x", "install", "mail");
        t.ask(HOME, "y", "list");
        await t.answer("y");
        say(socket, gap(1, 3));
        await run(60_000);
        socket.onclose!();
        await run(60_000);

        expect(t.posted.length).toBeGreaterThan(10);
        // The tokens reached the node...
        const wire = socket.sent.map((b) => new TextDecoder().decode(b)).join("\n");
        expect(wire).toContain("SECRET-alice-tokens");
        expect(wire).toContain("SECRET-alice-chat");
        // ...and only the token of the app each query is for.
        for (const sent of socket.read(1)) {
            if (!sent.query) continue;
            const app = sent.query.service === TOKENS ? "tokens" : "chat";
            expect(sent.token).toBe(SESSION_TOKENS[`${app}:alice`]);
        }
        expect(wire).not.toContain("SECRET-alice-www");
        expect(wire).not.toContain("SECRET-bob");
        // No message to a page holds a token, an answer or an event's
        // bytes, in any encoding of the message.
        for (const { data, target } of t.posted) {
            expect(target).toBe(HOME);
            expect(target).not.toBe("*");
            const text = JSON.stringify(data, (_key, value) =>
                value instanceof Uint8Array
                    ? `bytes:${new TextDecoder().decode(value)}`
                    : typeof value === "bigint"
                      ? value.toString()
                      : value,
            );
            expect(text).not.toContain("SECRET");
            expect(text).not.toContain("ANSWER-BODY");
            expect(text).not.toContain("EVENT");
            expect(text).not.toContain("bytes:");
            expect(text).not.toContain("{ wallet }");
            // The kinds of message there are.
            expect(["feed", "apps", "error"]).toContain(data.payload.kind);
            // The names of the members, too: nothing but what is declared.
            expect(Object.keys(data).sort()).toEqual(["id", "payload", "type"]);
            if (data.payload.kind === "feed")
                expect(Object.keys(data.payload.feed).sort()).toEqual(
                    expect.arrayContaining(["apps", "connection", "counters", "notices", "signedIn"]),
                );
        }
    });
});
