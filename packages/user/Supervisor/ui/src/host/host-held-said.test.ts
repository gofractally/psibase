// @vitest-environment node
// A HELD SUBSCRIPTION IS SAID TO THE APP'S PAGES (host.ts `saysHeld`, `stateTo`, `passedOn`, `HELD_REASON`).
//
// While a subscription of an app's is held (host.ts `due`) nothing of the app is followed, and nobody asks for more
// until a person's moment. Its plugin is told nothing new, so a page that goes by its plugin went on saying that it
// is live: SEEN ON A NODE, 2026-12-21, an exchange's page said so for a minute while nothing was asked for it.
//
// THE RULE: the host tells the app's PAGES, in the state it tells them, that what they show is "not live", with the
// reason in words, from the hold until the subscription is passed on AND ANSWERED; then "live" again. Each change is
// told once, when the host's turn is over. The dock's own channel to the app's plugin is not told (the dock takes
// "not live" there for a host that lost the network), and a guest's page is not. While the socket's own word is not
// "live", that word is what a page is told. No timer says anything.
import { frame, update } from "./service-fixture";
import { describe, expect, it } from "vitest";

import type { HostCall, Outcome } from "./broker";
import { type Channel, ClientHost, HELD_REASON, type HostDeps, type Payload } from "./host";
import { DOCK_APP } from "./origin";
import { memorySubscribed } from "./subscribed";

const turns = () => new Promise((r) => setTimeout(r, 5));

/** A smallest client plugin (wasm-module.test.ts): memory, alloc, deliver, schema, _initialize. */
const smallest = (): Uint8Array => {
    const text = (s: string) => [s.length, ...new TextEncoder().encode(s)];
    const section = (id: number, body: number[]) => [id, body.length, ...body];
    const exported = (name: string, kind: number, index: number) => [...text(name), kind, index];
    const exports = [exported("memory", 2, 0), exported("alloc", 0, 1), exported("deliver", 0, 2), exported("schema", 0, 3), exported("_initialize", 0, 4)];
    return Uint8Array.from([
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        ...section(1, [4, 0x60, 0, 1, 0x7f, 0x60, 1, 0x7f, 1, 0x7f, 0x60, 2, 0x7f, 0x7f, 0, 0x60, 0, 0]),
        ...section(3, [5, 0, 1, 2, 1, 3]),
        ...section(5, [1, 0, 1]),
        ...section(7, [exports.length, ...exports.flat()]),
        ...section(10, [5, ...[4, 0, 0x41, 1, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b]]),
    ]);
};

type Reply = { id: number; method: string; value: unknown };
const APP = "market";
/** What a page of the app is told while a subscription of the app's is held, as `states` says it. */
const HELD = `not live: ${HELD_REASON}`;

/** A query text that cannot be made ready, where the host has a compiler (`made({ compiler: true })`). */
const UNREADY = "{ unready }";

/**
 * A host of `user` ("": a guest) with a clock and timers the test moves, an event socket that keeps what it is sent
 * and says what the test gives it, and channels that keep what they are sent. THE PLUGIN IS PLAYED, and the host
 * talks to it AS IT DOES TO A BROKER: a turn of the plugin is an outcome with the host calls it makes (`turn`), and
 * the host's answer to a call of its is handed to it (`hostReply`), where the test says which host calls the plugin
 * makes on hearing it (`plugin.heard`), in the same turn. `compiler`: the host has a compiler of queries, which makes
 * nothing of a text (it goes to the node as it is), a turn later, and fails `UNREADY`.
 */
const made = ({ user = "alice", compiler = false } = {}) => {
    let now = 1_000_000;
    const timers: { at: number; run: () => void }[] = [];
    const messages = new WeakMap<ArrayBuffer, unknown>();
    type Fake = { onopen: ((e: unknown) => void) | null; onmessage: ((e: unknown) => void) | null; onclose: ((e: unknown) => void) | null; sent: any[] };
    const sockets: Fake[] = [];
    const replies: Reply[] = [];
    const plugin: { heard?: (reply: Reply) => HostCall[] | void } = {};
    const host = new ClientHost({
        user,
        chain: "c0ffee",
        session: 1,
        token: () => "the-token",
        subscribed: memorySubscribed(),
        loadPlugin: async () => new WebAssembly.Module(smallest() as BufferSource),
        read: async () => {
            throw new Error("nothing is read in this test");
        },
        query: async () => {
            throw new Error("nothing is read in this test");
        },
        headStamp: async () => 0,
        ...(compiler
            ? {
                  pql: {
                      compile: async (_app: string, query: string) => {
                          if (query === UNREADY) throw new Error("refused: the query could not be made ready");
                          return undefined;
                      },
                      forget: () => undefined,
                      resetNames: () => undefined,
                      displayAccounts: () => undefined,
                  },
              }
            : {}),
        socket: {
            // A message is what the test hands over; what is sent is kept as it was given.
            codec: { pack: (request: unknown) => request, unpack: (data: ArrayBuffer) => messages.get(data), blockEvent: () => undefined },
            accountNumber: () => 1n,
            connect: () => {
                const socket = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [] as any[], send: (data: unknown) => void socket.sent.push(data), close: () => undefined };
                sockets.push(socket);
                return socket;
            },
        },
        now: () => now,
        setTimeout: (run: () => void, ms: number) => timers.push({ at: now + ms, run }),
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const nothing = { log: [], outside: [], hostCalls: [] as HostCall[], nextDeadline: 0 };
    let requests = 0;
    const taken = () => ({ ...nothing, error: null, request: ++requests });
    const inner = host as unknown as { start(): Promise<void>; broker: unknown; process(outcome: Outcome): void };
    inner.start = async () =>
        void (inner.broker = {
            listen: () => undefined,
            addPlugin: () => nothing,
            setFuelApp: () => undefined,
            call: taken,
            callShown: taken,
            live: taken,
            cancel: () => nothing,
            // THE HOST ANSWERS A CALL OF THE PLUGIN'S: the plugin hears it, and what it does about it is in this outcome.
            serviceReply: (id: number, failed: boolean, body: Uint8Array) => {
                const reply = { id, method: failed ? "error" : "next", value: failed ? new TextDecoder().decode(body) : update.decode(body) };
                replies.push(reply);
                return { ...nothing, hostCalls: plugin.heard?.(reply) ?? [] };
            },
            hostReply: (id: number, method: string, json: string) => {
                const reply = { id, method, value: JSON.parse(json) };
                replies.push(reply);
                return { ...nothing, hostCalls: plugin.heard?.(reply) ?? [] };
            },
        });
    let last = 100;
    const hostCall = (id: number, method: string, json: string, notification: boolean) => ({ id, from: APP, app: APP, origin: APP, root: 0, notification, confirm: false, method, json }) as unknown as HostCall;
    /** The plugin's call to subscribe to `text`, OF ITS OWN ACCORD (no page's call is at its root). */
    const subscribes = (text: string) => ({
        ...hostCall(++last, "subscribe", "", false),
        ...frame("subscribe", { request: { content_type: "application/graphql", body: new TextEncoder().encode(text) } }),
    });
    /** The broker's word that the plugin let go of the stream of `call`. */
    const letsGo = (call: HostCall) => hostCall(call.id, "cancelled", '{"unreadable":"no method cancelled"}', true);
    /** The plugin's call for a service this host does not have (a plugin written for a newer host): the host answers it AT ONCE, inside the turn. */
    const asksNewer = () => hostCall(++last, "service_of_a_newer_host", "{}", false);
    /** ONE TURN OF THE PLUGIN: it makes these host calls, in this order. */
    const turn = (...calls: HostCall[]) => inner.process({ ...nothing, error: null, request: 0, hostCalls: calls } as unknown as Outcome);
    /** The subscriptions the node was asked for so far, by their numbers. */
    const asked = () => sockets.flatMap((s) => s.sent.filter((m) => m.query).map((m) => m.query.sub as number));
    /** The clock moves on by `ms`, and the timers due by then run. */
    const pass = async (ms: number) => {
        now += ms;
        for (const due of timers.filter((t) => t.at <= now)) {
            timers.splice(timers.indexOf(due), 1);
            due.run();
        }
        await turns();
    };
    const said = (message: unknown) => {
        const data = new ArrayBuffer(1);
        messages.set(data, message);
        sockets[sockets.length - 1].onmessage!({ data });
    };
    /** The node answers subscription `sub` (status 200), as of `block`. */
    const answers = (sub: number, block: number) => said({ type: "result", sub, block, status: 200, body: new TextEncoder().encode("the list") });
    /** The node refuses subscription `sub` (403). */
    const refuses = (sub: number) => said({ type: "result", sub, block: 10, status: 403, body: new TextEncoder().encode("permission denied") });
    /** A channel of the app, attached, that keeps what it is sent; `states`: each state it was told, with its reason where it has one. */
    const attached = async (more: Partial<Channel>) => {
        const got: Payload[] = [];
        const channel: Channel = { app: APP, ...more, send: (payload) => void got.push(payload) };
        host.attach(channel);
        await turns();
        return { channel, states: () => got.flatMap((p) => (p.kind === "state" ? [p.state.reason ? `${p.state.status}: ${p.state.reason}` : p.state.status] : [])) };
    };
    /** A PAGE of the app (`Channel.page`). */
    const page = () => attached({ page: true });
    /** The socket is open and the node has said it is subscribed. */
    const up = async () => {
        await turns();
        sockets[sockets.length - 1].onopen!({});
        said({ type: "subscribed", block: 10 });
    };
    return { host, subscribes, letsGo, asksNewer, turn, asked, pass, said, answers, refuses, attached, page, up, plugin, sockets, timers, replies };
};
type Made = ReturnType<typeof made>;

const LIST = "{ markets }";

/**
 * A plugin that KEEPS ITS SUBSCRIPTION UP: told that its subscription failed, it subscribes to the same again in the
 * same turn. It subscribes, and THE NODE REFUSES IT: its next one is held (host.ts `due`).
 */
const refusedOnce = async (h: Made) => {
    h.plugin.heard = (reply) => (reply.method === "error" ? [h.subscribes(LIST)] : []);
    h.turn(h.subscribes(LIST));
    await h.up();
    h.refuses(1);
    expect(h.asked()).toEqual([1]);
};

describe("a subscription of an app's is held", () => {
    it("THE APP'S PAGE IS TOLD that what it shows is not live, with the reason, once; and LIVE AGAIN when a moment has passed it on AND the node has answered it, not before; no timer says anything", async () => {
        const h = made();
        const view = await h.page();
        const first = h.subscribes(LIST);
        h.turn(first);
        await h.up();
        h.answers(1, 10);
        expect(view.states()).toEqual(["starting", "live"]);
        // The plugin lets go of it as soon as it was answered and asks the same again: that one is held.
        await h.pass(100);
        h.turn(h.letsGo(first), h.subscribes(LIST));
        expect(h.asked()).toEqual([1]);
        expect(view.states()).toEqual(["starting", "live", HELD]);
        // (A moment inside the wait passes nothing on and says nothing; and time alone does neither, however long.)
        await h.pass(1999);
        h.host.pageFront(view.channel);
        await h.pass(24 * 60 * 60_000);
        expect(h.asked()).toEqual([1]);
        expect(view.states()).toEqual(["starting", "live", HELD]);
        // A moment after the wait has it asked for. It is not answered yet: nothing is followed yet, and nothing new is said.
        h.host.pageFront(view.channel);
        expect(h.asked()).toEqual([1, 2]);
        expect(view.states()).toEqual(["starting", "live", HELD]);
        h.answers(2, 11);
        expect(view.states()).toEqual(["starting", "live", HELD, "live"]);
        // (And each later word of that subscription says nothing more.)
        h.said({ type: "events", sub: 2, block: 12, bodies: [] });
        await h.pass(60_000);
        expect(view.states()).toEqual(["starting", "live", HELD, "live"]);
    });

    it("passed on and REFUSED AGAIN, it is held again: the page was told that it is not live, and is told nothing new, until one is answered", async () => {
        const h = made();
        const view = await h.page();
        await refusedOnce(h);
        expect(view.states()).toEqual(["starting", "live", HELD]);
        await h.pass(2000);
        h.host.pageFront(view.channel);
        expect(h.asked()).toEqual([1, 2]);
        h.refuses(2);
        expect(view.states()).toEqual(["starting", "live", HELD]);
        await h.pass(4000);
        h.host.pageFront(view.channel);
        expect(h.asked()).toEqual([1, 2, 3]);
        h.answers(3, 12);
        expect(view.states()).toEqual(["starting", "live", HELD, "live"]);
    });

    it("its plugin LETS GO of the one that is held and ANOTHER is held in the same turn: nothing is said, whatever the host answers in between; it lets go of that and asks nothing more: live again", async () => {
        const h = made();
        const view = await h.page();
        h.turn(h.subscribes(LIST));
        await h.up();
        h.refuses(1);
        // (After a refusal whatever the app asks is held.)
        const second = h.subscribes("{ markets mine: orders }");
        h.turn(second);
        expect(view.states()).toEqual(["starting", "live", HELD]);
        const third = h.subscribes(LIST);
        h.turn(h.letsGo(second), third);
        expect(view.states()).toEqual(["starting", "live", HELD]);
        // (Between the two the plugin asks for something the host answers at once: that answer is a turn inside this one.)
        const fourth = h.subscribes("{ markets mine: orders }");
        h.turn(h.letsGo(third), h.asksNewer(), fourth);
        expect(h.replies.map((r) => r.method)).toEqual(["error", "error"]);
        expect(view.states()).toEqual(["starting", "live", HELD]);
        h.turn(h.letsGo(fourth));
        expect(view.states()).toEqual(["starting", "live", HELD, "live"]);
        expect(h.asked()).toEqual([1]);
    });

    it("its plugin lets go of one that was PASSED ON, before the node answered it: nothing of the app's is waited for, and the page is told live", async () => {
        const h = made();
        const view = await h.page();
        h.turn(h.subscribes(LIST));
        await h.up();
        h.refuses(1);
        const second = h.subscribes(LIST);
        h.turn(second);
        await h.pass(2000);
        h.host.pageFront(view.channel);
        expect(h.asked()).toEqual([1, 2]);
        expect(view.states()).toEqual(["starting", "live", HELD]);
        h.turn(h.letsGo(second));
        expect(view.states()).toEqual(["starting", "live", HELD, "live"]);
    });

    it("one that is held only AFTER its query was made ready (another of the app's failed meanwhile), outside any turn of the plugin's: said then", async () => {
        const h = made({ compiler: true });
        const view = await h.page();
        // In one turn: a query that cannot be made ready, and the list. Both are passed to the compiler; the first
        // fails there, and the list, made ready after that, is held.
        h.turn(h.subscribes(UNREADY), h.subscribes(LIST));
        expect(view.states()).toEqual(["starting", "live"]);
        await turns();
        expect(h.replies.map((r) => r.method)).toEqual(["error"]);
        expect(h.asked()).toEqual([]);
        expect(view.states()).toEqual(["starting", "live", HELD]);
    });

    it("A PAGE THAT CONNECTS WHILE IT IS HELD is told so when its plugin is there, and live when it is answered", async () => {
        const h = made();
        const view = await h.page();
        await refusedOnce(h);
        // (Inside the wait: this page's connecting is a moment that passes nothing on.)
        const second = await h.page();
        expect(h.asked()).toEqual([1]);
        expect(second.states()).toEqual(["starting", HELD]);
        await h.pass(2000);
        h.host.pageFront(second.channel);
        h.answers(2, 11);
        expect(second.states()).toEqual(["starting", HELD, "live"]);
        expect(view.states()).toEqual(["starting", "live", HELD, "live"]);
    });

    it("THE DOCK'S OWN CHANNEL to the app's plugin is told nothing of it: to the dock, not live is a host that lost the network", async () => {
        const h = made();
        const view = await h.page();
        const docks = await h.attached({ shell: DOCK_APP });
        await refusedOnce(h);
        expect(view.states()).toEqual(["starting", "live", HELD]);
        expect(docks.states()).toEqual(["starting", "live"]);
        // (Nor when it connects while one is held.)
        expect((await h.attached({ shell: DOCK_APP })).states()).toEqual(["starting", "live"]);
    });

    it("A GUEST'S page is told nothing of it: nothing of a service is followed for a guest, and its plugin was told so", async () => {
        const h = made({ user: "" });
        const view = await h.page();
        h.plugin.heard = (reply) => (reply.method === "error" ? [h.subscribes(LIST)] : []);
        h.turn(h.subscribes(LIST));
        // (The first was failed at once, as not signed in; the one the plugin made on hearing that is held: none reached the node.)
        expect(h.replies.map((r) => r.method)).toEqual(["error"]);
        expect(h.asked()).toEqual([]);
        expect(view.states()).toEqual(["starting", "live"]);
        expect((await h.page()).states()).toEqual(["starting", "live"]);
    });

    it("WHILE THE CONNECTION TO THE NODE IS LOST the page is told that, once, whatever is held or let go of meanwhile; when it is made again, a page whose app's subscription is still held is told NOT LIVE, and one whose is not is told live", async () => {
        const h = made();
        const view = await h.page();
        h.plugin.heard = undefined;
        h.turn(h.subscribes(LIST));
        await h.up();
        h.refuses(1);
        const second = h.subscribes(LIST);
        h.turn(second);
        expect(view.states()).toEqual(["starting", "live", HELD]);
        h.sockets[0].onclose!({ code: 1006 });
        const lost = view.states().at(-1)!;
        expect(lost).toMatch(/^stale: /);
        expect(view.states()).toEqual(["starting", "live", HELD, lost]);
        // (Let go of, and another held, while it is lost: the page was told what is the matter, and is told nothing.)
        h.turn(h.letsGo(second));
        const third = h.subscribes(LIST);
        h.turn(third);
        expect(view.states()).toEqual(["starting", "live", HELD, lost]);
        // The connection is made again (the socket's own pause), and the node says it is subscribed.
        await h.pass(10_000);
        expect(h.sockets).toHaveLength(2);
        await h.up();
        expect(view.states()).toEqual(["starting", "live", HELD, lost, "starting", HELD]);
        // Lost again; the plugin lets go of what was held; made again: live.
        h.sockets[1].onclose!({ code: 1006 });
        h.turn(h.letsGo(third));
        await h.pass(10_000);
        expect(h.sockets).toHaveLength(3);
        await h.up();
        expect(view.states().slice(6).map((s) => s.replace(/: .*/, ""))).toEqual(["stale", "starting", "live"]);
        expect(h.asked()).toEqual([1]);
    });
});
