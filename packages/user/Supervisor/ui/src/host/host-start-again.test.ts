// @vitest-environment node
// THE HOST'S OWN START, AND A PLUGIN'S, WHEN IT FAILS (host.ts `start`, `plugin`; gofractally/psibase#3153).
//
// Seen on a node: a host that was refused a Wasm memory as it started kept that failure for its life. Every later
// ask was answered in the same millisecond with the first failure's words, while the tab had room for 118
// memories; the person's "Try again" could start nothing, and only loading the tab again helped.
//
//  1. A start that failed is NOT KEPT: whoever waited gets that one failure, the next ask starts anew.
//  2. A start refused FOR WANT OF A WASM MEMORY has the host's pages make room (room.ts) and is tried again, a
//     bounded number of times, before anybody is told anything.
//  Nothing is started by the clock.
import { afterEach, describe, expect, it, vi } from "vitest";

import { Broker } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload } from "./host";
import { ROOM_ROUNDS } from "./room";
import { type PluginModule, startPlugin } from "./wasm-module";
import { channelOf } from "../test/named";

vi.mock("./wasm-module", async (original) => ({ ...(await original<typeof import("./wasm-module")>()), startPlugin: vi.fn() }));

const turns = () => new Promise((r) => setTimeout(r, 5));
const WORDS = "WebAssembly.instantiate(): Out of memory: Cannot allocate Wasm memory for new instance";
/** The engine's refusal of a memory (Chromium's: the kind is what the host reads). */
const noRoom = () => new RangeError(WORDS);
/** The smallest module there is: one memory. Only handed about here; `startPlugin` is this test's own. */
const MODULE = new WebAssembly.Module(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 5, 3, 1, 0, 1, 7, 5, 1, 1, 109, 2, 0]));
const empty = { error: null, request: 0, hostCalls: [], outside: [], log: [], nextDeadline: 0 };

/**
 * A host whose own start (the broker's) fails with each of `brokerFails` in turn and then goes, and whose plugins'
 * starts fail with each of `pluginFails` in turn and then go. `room`: "none", the host is given nobody to ask;
 * "held", the pages answer when the test says. `plugin`: the apps have one (else the node says there is none).
 */
const made = (o: { brokerFails?: unknown[]; pluginFails?: unknown[]; room?: "none" | "held"; plugin?: true } = {}) => {
    const n = { files: 0, brokerStarts: 0, pluginStarts: 0, rooms: 0, added: [] as string[], asked: [] as string[] };
    const timers: { run: () => void; ms: number }[] = [];
    const log: string[] = [];
    const held: (() => void)[] = [];
    const broker = {
        listsVerifiers: () => undefined,
        loadsPlugins: () => undefined,
        listen: () => undefined,
        addPlugin: (app: string) => (n.added.push(app), empty),
        // (A plugin that runs answers at once: a call with "ok", a live query with its first answer.)
        call: (app: string, method: string) => {
            const request = n.asked.push(`call ${app}.${method}`);
            return { ...empty, request, outside: [{ to: `${app}/view`, from: app, inReplyTo: request, method: "ok", json: "[]" }] };
        },
        live: (app: string) => {
            const request = n.asked.push(`live ${app}`);
            return { ...empty, request, outside: [{ to: `${app}/view`, from: app, inReplyTo: request, method: "next", json: "", live: { block: 7, pending: false, followed: false, answer: new Uint8Array([9]) } }] };
        },
    };
    vi.spyOn(Broker, "start").mockImplementation(async () => {
        const failure = (o.brokerFails ?? [])[n.brokerStarts++];
        if (failure !== undefined) throw failure;
        return broker as unknown as Broker;
    });
    vi.mocked(startPlugin).mockImplementation(async (name: string) => {
        const failure = (o.pluginFails ?? [])[n.pluginStarts++];
        if (failure !== undefined) throw failure;
        return { name, contract: 6, schema: () => new Uint8Array(), deliver: () => ({ sent: [], trapped: false }) } satisfies PluginModule;
    });
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        session: 1,
        token: () => "t",
        broker: async () => (n.files++, MODULE),
        loadPlugin: async () => (o.plugin ? MODULE : undefined),
        ...(o.room === "none" ? {} : { makeRoom: () => (n.rooms++, o.room === "held" ? new Promise<void>((resolve) => void held.push(resolve)) : Promise.resolve()) }),
        subscribed: { get: async () => false, set: async () => undefined },
        now: () => 0,
        setTimeout: (run: () => void, ms: number) => void timers.push({ run, ms }),
        clearTimeout: () => undefined,
        log: (line: string) => void log.push(line),
    } as unknown as HostDeps);
    /** A page of `app`; with `shows`, the channel of a frame that shows one stored action of it, as the dock names it on this host. */
    const page = (app: string, shows: Partial<Channel> = {}) => {
        const said: Payload[] = [];
        const channel: Channel = channelOf({ app, ...shows, send: (payload) => void said.push(payload) });
        const states = () => said.flatMap((p) => (p.kind === "state" ? [`${p.state.status}${p.state.reason ? `: ${p.state.reason}` : ""}`] : []));
        const replies = () => said.flatMap((p) => (p.kind === "reply" ? [p.ok ? "ok" : `${p.code}: ${p.message}`] : []));
        /** Everything the page was told, in order: its states, the replies to its calls, its live queries' answers and ends. */
        const heard = () =>
            said.flatMap((p) =>
                p.kind === "state"
                    ? [`state ${p.state.status}${p.state.reason ? `: ${p.state.reason}` : ""}`]
                    : p.kind === "reply"
                      ? [`reply ${p.id} ${p.ok ? "ok" : `${p.code}: ${p.message}`}`]
                      : p.kind === "live"
                        ? [`live ${p.id}`]
                        : p.kind === "live-end"
                          ? [`live-end ${p.id}: ${p.message}`]
                          : [],
            );
        return { channel, states, replies, heard };
    };
    return { host, page, n, timers, log, held };
};

afterEach(() => vi.restoreAllMocks());

describe("the host's own start failed", () => {
    it("ONCE: the page is told why; the next ask (the person's Try again: the page opens its live query anew) STARTS ANEW, and the page is told what came of that", async () => {
        const h = made({ brokerFails: [new Error("the broker could not be started")] });
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        expect(shop.states()).toEqual(["starting", "stale: the broker could not be started"]);
        expect(h.n.brokerStarts).toBe(1);
        h.host.live(shop.channel, 1, new Uint8Array([1]));
        await turns();
        expect(h.n.brokerStarts).toBe(2);
        // (The start went; the node then says this app has no plugin. With one there the page would be live.)
        expect(shop.states().slice(2)).toEqual(["starting", "stale: shop has no client plugin"]);
    });

    it("A CHANNEL THAT SHOWS ONE STORED ACTION is told why as a page is, and what came of the start that its next ask begins", async () => {
        const h = made({ brokerFails: [new Error("the broker could not be started")] });
        const shows = h.page("shop", { shell: "home", ticket: 7n, session: 1 });
        h.host.attach(shows.channel);
        await turns();
        h.host.live(shows.channel, 1, new Uint8Array([1]));
        await turns();
        expect(shows.states()).toEqual(["starting", "stale: the broker could not be started", "starting", "stale: shop has no client plugin"]);
    });

    it("a CALL after it starts anew as well, and is answered from the new start, not with the old failure's words", async () => {
        const h = made({ brokerFails: [new Error("the broker could not be started")] });
        const roles = h.page("roles");
        h.host.call(roles.channel, 1, "roles_of", "{}");
        await turns();
        expect(roles.replies()).toEqual(["unavailable: the broker could not be started"]);
        h.host.call(roles.channel, 2, "roles_of", "{}");
        await turns();
        expect(h.n.brokerStarts).toBe(2);
        expect(roles.replies().slice(1)).toEqual(["unavailable: roles has no client plugin"]);
    });

    it("whoever was waiting for it gets THAT ONE failure: it was one start, not one for each of them", async () => {
        const h = made({ brokerFails: [new Error("the broker could not be started")] });
        const shop = h.page("shop");
        const chat = h.page("chat");
        h.host.attach(shop.channel);
        h.host.attach(chat.channel);
        h.host.call(shop.channel, 1, "list", "{}");
        await turns();
        expect([h.n.files, h.n.brokerStarts]).toEqual([1, 1]);
        expect(shop.states()).toEqual(["starting", "stale: the broker could not be started"]);
        expect(chat.states()).toEqual(["starting", "stale: the broker could not be started"]);
        expect(shop.replies()).toEqual(["unavailable: the broker could not be started"]);
    });

    it("every time: each ask is one new start, and each is told the failure of ITS start", async () => {
        const h = made({ brokerFails: [new Error("first"), new Error("second"), new Error("third")] });
        const roles = h.page("roles");
        for (const id of [1, 2, 3]) {
            h.host.call(roles.channel, id, "roles_of", "{}");
            await turns();
        }
        expect(h.n.brokerStarts).toBe(3);
        expect(roles.replies()).toEqual(["unavailable: first", "unavailable: second", "unavailable: third"]);
    });

    it("NOTHING STARTS IT AGAIN BY THE CLOCK: with every timer the host set run, and time gone by, there is no second start until somebody asks", async () => {
        const h = made({ brokerFails: [new Error("the broker could not be started")] });
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        for (const timer of h.timers.splice(0)) timer.run();
        await turns();
        for (const timer of h.timers.splice(0)) timer.run();
        await turns();
        expect(h.n.brokerStarts).toBe(1);
        expect(shop.states()).toEqual(["starting", "stale: the broker could not be started"]);
    });
});

describe("the host's own start went", () => {
    it("and is KEPT: no later ask starts the broker again", async () => {
        const h = made();
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        h.host.live(shop.channel, 1, new Uint8Array([1]));
        h.host.call(h.page("chat").channel, 1, "list", "{}");
        await turns();
        expect([h.n.files, h.n.brokerStarts, h.n.rooms]).toEqual([1, 1, 0]);
    });
});

describe("the host's own start was refused for want of a Wasm memory", () => {
    it("ONCE: its pages are asked for room once, the start is tried again and goes; the page is told nothing of the refusal, and the broker's file is not fetched again", async () => {
        const h = made({ brokerFails: [noRoom()] });
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        expect([h.n.rooms, h.n.brokerStarts, h.n.files]).toEqual([1, 2, 1]);
        expect(shop.states()).toEqual(["starting", "stale: shop has no client plugin"]);
        // (Said where an operator, or a walk, can read it: which start, and that room was asked for.)
        expect(h.log.filter((line) => /room/.test(line))).toEqual(["the host's own start was refused for want of a Wasm memory: the pages are asked to make room"]);
    });

    it("the second try waits for the pages' answer and comes with it: until then the page is `starting`, and no timer was set for it", async () => {
        const h = made({ brokerFails: [noRoom()], room: "held" });
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        expect([h.n.rooms, h.n.brokerStarts]).toEqual([1, 1]);
        expect(shop.states()).toEqual(["starting"]);
        expect(h.timers).toEqual([]);
        h.held[0]();
        await turns();
        expect([h.n.rooms, h.n.brokerStarts]).toEqual([1, 2]);
        expect(shop.states()).toEqual(["starting", "stale: shop has no client plugin"]);
    });

    it(`EVERY TIME: room is asked for ${ROOM_ROUNDS} times and no more, and then the page is told the engine's own words, as before; the person's Try again starts anew, with room asked for again`, async () => {
        const h = made({ brokerFails: [noRoom(), noRoom(), noRoom(), noRoom()] });
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        expect([h.n.rooms, h.n.brokerStarts]).toEqual([ROOM_ROUNDS, ROOM_ROUNDS + 1]);
        expect(shop.states()).toEqual(["starting", `stale: ${WORDS}`]);
        h.host.live(shop.channel, 1, new Uint8Array([1]));
        await turns();
        // (The fourth start was refused, room was asked for a third time, and the fifth went.)
        expect([h.n.rooms, h.n.brokerStarts]).toEqual([ROOM_ROUNDS + 1, ROOM_ROUNDS + 3]);
        expect(shop.states().slice(2)).toEqual(["starting", "stale: shop has no client plugin"]);
    });

    it("a failure of ANOTHER kind asks nobody for room: the page is told it at once", async () => {
        const h = made({ brokerFails: [new WebAssembly.LinkError("the broker does not link")] });
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        expect([h.n.rooms, h.n.brokerStarts]).toEqual([0, 1]);
        expect(shop.states()).toEqual(["starting", "stale: the broker does not link"]);
    });

    it("a host that was given NOBODY TO ASK (it runs in the page itself) tries once and says the refusal", async () => {
        const h = made({ brokerFails: [noRoom()], room: "none" });
        const shop = h.page("shop");
        h.host.attach(shop.channel);
        await turns();
        expect(h.n.brokerStarts).toBe(1);
        expect(shop.states()).toEqual(["starting", `stale: ${WORDS}`]);
    });
});

describe("a plugin's start was refused for want of a Wasm memory", () => {
    it("ONCE: the pages are asked for room once and the plugin is started again, from the module it was compiled to; the plugin runs", async () => {
        const h = made({ plugin: true, pluginFails: [noRoom()] });
        expect(await h.host.plugin("shop")).toBe(true);
        expect([h.n.rooms, h.n.pluginStarts, h.n.brokerStarts]).toEqual([1, 2, 1]);
        expect(vi.mocked(startPlugin).mock.calls.map((call) => [call[0], call[1]])).toEqual([["shop", MODULE], ["shop", MODULE]]);
        expect(h.n.added).toEqual(["shop"]);
        expect(h.log.filter((line) => /room/.test(line))).toEqual(["the start of shop's plugin was refused for want of a Wasm memory: the pages are asked to make room"]);
    });

    it(`EVERY TIME: room is asked for ${ROOM_ROUNDS} times, the start fails with the engine's refusal, and nothing of the plugin is added; the next ask starts it anew`, async () => {
        const refusals = [noRoom(), noRoom(), noRoom()];
        const h = made({ plugin: true, pluginFails: refusals });
        await expect(h.host.plugin("shop")).rejects.toBe(refusals[2]);
        expect([h.n.rooms, h.n.pluginStarts]).toEqual([ROOM_ROUNDS, ROOM_ROUNDS + 1]);
        expect(h.n.added).toEqual([]);
        await turns();
        expect(await h.host.plugin("shop")).toBe(true);
        expect([h.n.rooms, h.n.pluginStarts, h.n.brokerStarts]).toEqual([ROOM_ROUNDS, ROOM_ROUNDS + 2, 1]);
        expect(h.n.added).toEqual(["shop"]);
    });

    // WHAT THE ONES WHO WAIT ON THAT START HEAR (seen on a node: the dock's read of an account's roles, a call, met a
    // plugin's start that was refused; a page's live query waits on the same start). Each waits on the one start, so
    // none is told the refusal that room was made for: not as "stale", not as a reply, not as the query's end.
    it("ONCE, with a page's CALL and its LIVE QUERY waiting on it: until the pages have made room the page is `starting` and is told nothing else, the clock starts nothing; then each is answered from the second start", async () => {
        const h = made({ plugin: true, pluginFails: [noRoom()], room: "held" });
        const roles = h.page("roles");
        h.host.attach(roles.channel);
        h.host.call(roles.channel, 1, "roles_of", "{}");
        h.host.live(roles.channel, 2, new Uint8Array([1]));
        await turns();
        for (const timer of h.timers.splice(0)) timer.run();
        await turns();
        expect([h.n.rooms, h.n.pluginStarts]).toEqual([1, 1]);
        expect(roles.heard()).toEqual(["state starting"]);
        // (Nothing was asked of a plugin that does not run yet.)
        expect(h.n.asked).toEqual([]);
        h.held[0]();
        await turns();
        expect([h.n.rooms, h.n.pluginStarts]).toEqual([1, 2]);
        expect(h.n.asked).toEqual(["call roles.roles_of", "live roles"]);
        expect(roles.heard()).toEqual(["state starting", "state live", "reply 1 ok", "live 2"]);
    });

    it("a failure of ANOTHER kind (the module traps as it starts) asks nobody for room", async () => {
        const trap = new WebAssembly.RuntimeError("unreachable");
        const h = made({ plugin: true, pluginFails: [trap] });
        await expect(h.host.plugin("shop")).rejects.toBe(trap);
        expect([h.n.rooms, h.n.pluginStarts]).toEqual([0, 1]);
    });

    it("one app's refusal is its own: another app's plugin, started meanwhile, asks for nothing", async () => {
        const h = made({ plugin: true, pluginFails: [noRoom()], room: "held" });
        const shop = h.host.plugin("shop");
        await turns();
        expect([h.n.rooms, h.n.pluginStarts]).toEqual([1, 1]);
        expect(await h.host.plugin("chat")).toBe(true);
        expect([h.n.rooms, h.n.pluginStarts]).toEqual([1, 2]);
        h.held[0]();
        expect(await shop).toBe(true);
        expect([h.n.rooms, h.n.pluginStarts]).toEqual([1, 3]);
        expect(h.n.added).toEqual(["chat", "shop"]);
    });
});
