// @vitest-environment node
// AFTER A SUBSCRIPTION CAME TO NOTHING THE APP'S NEXT ONE IS HELD FOR A PERSON'S MOMENT, AND NO TIMER ASKS FOR IT
// (host.ts `due`, `passOn`, `retryAfter`). What comes to nothing: the service answered a status other than 200; the
// query could not be made ready (pql.test.ts has that one); or the plugin let go of the answer at once (`letGo`: a
// service that answers its query with a refusal inside a GraphQL answer, status 200, as the wallet's query did when it
// asked for an account the node does not take the caller for).
//
// A plugin that keeps its subscription up asks again the moment one ends, or after a pause of its own. The host used
// to pass that next one on by a timer of its own (2 s, doubling to a minute): the node was asked again and again for
// as long as the page was open, whatever the refusal was. Now the next one's call stays open, nothing is scheduled,
// and it is passed on at a moment of THAT APP that comes not sooner than that wait: a page of the app connects, calls
// its plugin, opens a live query on it, or its window comes to the front. The two loops the wait was put in for (a
// request in every turn of a plugin that asks again at once) still do not turn: the turns are counted here.
//
// AN APP THAT HAS NO CHANNEL OF ITS OWN IN THE HOST (its plugin runs because another app's plugin addressed it) has no
// moment of its own: a moment of any page in the host is taken for it, after its own wait (host.ts `momentFor`).
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps, KEPT_MS, toHex } from "./host";
import { DOCK_APP } from "./origin";
import { memorySubscribed } from "./subscribed";
import { channelOf } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 5));

/** A smallest client plugin (wasm-module.test.ts): memory, alloc, deliver, schema, contract (it says 4), _initialize. */
const smallest = (): Uint8Array => {
    const text = (s: string) => [s.length, ...new TextEncoder().encode(s)];
    const section = (id: number, body: number[]) => [id, body.length, ...body];
    const exported = (name: string, kind: number, index: number) => [...text(name), kind, index];
    const exports = [exported("memory", 2, 0), exported("alloc", 0, 1), exported("deliver", 0, 2), exported("schema", 0, 3), exported("contract", 0, 0), exported("_initialize", 0, 4)];
    return Uint8Array.from([
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        ...section(1, [4, 0x60, 0, 1, 0x7f, 0x60, 1, 0x7f, 1, 0x7f, 0x60, 2, 0x7f, 0x7f, 0, 0x60, 0, 0]),
        ...section(3, [5, 0, 1, 2, 1, 3]),
        ...section(5, [1, 0, 1]),
        ...section(7, [exports.length, ...exports.flat()]),
        ...section(10, [5, ...[4, 0, 0x41, 4, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b]]),
    ]);
};

type Reply = { id: number; method: string; value: unknown };

/**
 * A host of `user` (nobody: a guest) with a clock and timers the test moves, an event socket that keeps what it is
 * sent and says what the test gives it, and pages. Its plugins are played: a test makes their host calls, and says
 * what one does when a call of its is answered (`plugin.heard`).
 */
const made = (user: string) => {
    let now = 1_000_000;
    const timers: { at: number; run: () => void }[] = [];
    const messages = new WeakMap<ArrayBuffer, unknown>();
    const sockets: { onopen: ((e: unknown) => void) | null; onmessage: ((e: unknown) => void) | null; sent: any[] }[] = [];
    const replies: Reply[] = [];
    const plugin: { heard?: (reply: Reply) => void } = {};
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
    // (No broker in this test: a plugin that started is listed and says nothing; a page's call and its live query are taken and not answered.)
    const nothing = { log: [], outside: [], hostCalls: [], nextDeadline: 0 };
    let requests = 0;
    const taken = () => ({ ...nothing, error: null, request: ++requests });
    const inner = host as unknown as { start(): Promise<void>; broker: unknown; hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
    inner.start = async () => void (inner.broker = { listen: () => undefined, addPlugin: () => nothing, call: taken, callShown: taken, live: taken, cancel: () => nothing });
    inner.answer = (id, method, json) => {
        const reply = { id, method, value: JSON.parse(json) };
        replies.push(reply);
        plugin.heard?.(reply);
    };
    let last = 100;
    /** The plugin of `app` makes a host call, OF ITS OWN ACCORD (no page's call is at its root: `root` 0). */
    const call = (method: string, args: unknown, app = "tokens") => {
        const id = ++last;
        inner.hostCall({ id, from: app, app, origin: app, root: 0, notification: false, method, json: JSON.stringify(args) } as unknown as HostCall);
        return id;
    };
    /**
     * The plugin dropped the stream of call `id`, AS THE BROKER SAYS IT (rust/psibase_broker wasm.rs `host_call`): a
     * notification with the call's own id, whose empty body the broker has no shape for and calls unreadable.
     */
    const dropped = (id: number) =>
        inner.hostCall({ id, from: "tokens", app: "tokens", origin: "tokens", root: 0, notification: true, method: "cancelled", json: '{"unreadable":"no method cancelled"}' } as unknown as HostCall);
    /** What the socket was told to stop. */
    const stopped = () => sockets.flatMap((s) => s.sent.filter((m) => m.unsubscribe).flatMap((m) => m.unsubscribe as number[]));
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
    /** A page of `app`, not yet connected. */
    const page = (app: string): Channel => channelOf({ app, page: true, send: () => undefined });
    let numbers = 0;
    /** A number of a page's own for its next call or live query. */
    const number = () => ++numbers;
    return { host, call, dropped, stopped, asked, pass, said, page, number, plugin, sockets, timers, replies };
};
type Made = ReturnType<typeof made>;

const request = { content_type: "application/graphql", body: toHex(new TextEncoder().encode("{ wallet }")) };
/** The service's refusal as a GraphQL answer: status 200. */
const refusal = new TextEncoder().encode('{"errors":[{"message":"permission denied"}]}');
const DAY = 24 * 60 * 60_000;

/** EACH KIND OF A PERSON'S MOMENT for the app whose page `open` is (host.ts `moment`). */
const MOMENTS: { kind: string; comes: (h: Made, open: Channel) => void }[] = [
    { kind: "a page of the app connects", comes: (h, open) => h.host.attach(h.page(open.app)) },
    { kind: "a page of the app calls its plugin", comes: (h, open) => h.host.call(open, h.number(), "balance", "{}") },
    { kind: "a page of the app opens a live query on its plugin", comes: (h, open) => h.host.live(open, h.number(), new Uint8Array([1])) },
    { kind: "the page's window comes to the front", comes: (h, open) => h.host.pageFront(open) },
];

/**
 * A page of tokens is open, its plugin subscribes, and THE SERVICE REFUSES THE QUERY (403). `again`: the plugin
 * subscribes again at once, as one that keeps its subscription up does; that call's number is `next`.
 */
const refused = async (h: Made, again = true) => {
    const wallet = h.page("tokens");
    h.host.attach(wallet);
    await turns();
    h.call("subscribe", { request });
    await turns();
    h.sockets[0].onopen!({});
    h.said({ type: "subscribed", block: 10 });
    h.said({ type: "result", sub: 1, block: 10, status: 403, body: new TextEncoder().encode("permission denied") });
    const next = again ? h.call("subscribe", { request }) : 0;
    await turns();
    return { wallet, next };
};

// WHO IS SIGNED IN has no part in this beyond that somebody is (no account is compared, and the name reaches nothing
// that is looked at): each is run as a person whose name is readable and as one whose name is hashed (the names of
// entered-as.test.ts).
describe.each([
    { kind: "readable", user: "alice" },
    { kind: "hashed", user: "carolaccount1" },
])("after a subscription came to nothing, for a person with a $kind name", ({ user }) => {
    it("the service refused the query: for the plugin's next subscription NO timer is set", async () => {
        const h = made(user);
        await refused(h);
        expect(h.timers).toEqual([]);
    });

    it("its call stays open, unanswered, and the node is not asked, however long nothing happens", async () => {
        const h = made(user);
        await refused(h);
        await h.pass(DAY);
        expect(h.asked()).toEqual([1]);
        expect(h.replies.map((r) => r.method)).toEqual(["error"]);
    });

    it.each(MOMENTS)("AFTER THE WAIT nothing is asked until a moment; when $kind: the node is asked, once", async ({ comes }) => {
        const h = made(user);
        const { wallet } = await refused(h);
        await h.pass(2000);
        expect(h.asked()).toEqual([1]);
        comes(h, wallet);
        expect(h.asked()).toEqual([1, 2]);
        comes(h, wallet);
        expect(h.asked()).toEqual([1, 2]);
        await turns();
    });

    it.each(MOMENTS)("INSIDE THE WAIT, when $kind: nothing is asked and nothing is scheduled (so the wait's end is no event); the next moment after it asks", async ({ comes }) => {
        const h = made(user);
        const { wallet } = await refused(h);
        await h.pass(1999);
        comes(h, wallet);
        expect(h.asked()).toEqual([1]);
        expect(h.timers).toEqual([]);
        await h.pass(1);
        comes(h, wallet);
        expect(h.asked()).toEqual([1, 2]);
        await turns();
    });

    it.each(MOMENTS)("a moment of ANOTHER app ($kind) asks nothing for an app that has a page of its own here: its own page's moment decides", async ({ comes }) => {
        const h = made(user);
        const shop = h.page("echo");
        h.host.attach(shop);
        await refused(h);
        await h.pass(2000);
        comes(h, shop);
        expect(h.asked()).toEqual([1]);
        await turns();
    });

    it("a page of the app that is not attached here is nobody's moment", async () => {
        const h = made(user);
        await refused(h);
        await h.pass(2000);
        h.host.pageFront(h.page("tokens"));
        expect(h.asked()).toEqual([1]);
    });

    it("one the plugin LETS GO OF while it is held is never asked for", async () => {
        const h = made(user);
        const { wallet, next } = await refused(h);
        h.dropped(next);
        await h.pass(2000);
        h.host.call(wallet, h.number(), "balance", "{}");
        expect(h.asked()).toEqual([1]);
        await turns();
    });

    it("a plugin that pauses by itself before it subscribes again (as long as the wait) is held all the same: the wait alone passes nothing on", async () => {
        const h = made(user);
        const { wallet } = await refused(h, false);
        await h.pass(2000);
        h.call("subscribe", { request });
        expect(h.asked()).toEqual([1]);
        h.host.call(wallet, h.number(), "balance", "{}");
        expect(h.asked()).toEqual([1, 2]);
        await turns();
    });

    it("a moment after the wait at which nothing is held yet lets through what it causes: a plugin that subscribes when its page calls is asked for at once; inside the wait it is held", async () => {
        const h = made(user);
        const { wallet } = await refused(h, false);
        await h.pass(1999);
        h.host.call(wallet, h.number(), "balance", "{}");
        const early = h.call("subscribe", { request });
        expect(h.asked()).toEqual([1]);
        h.dropped(early);
        await h.pass(1);
        h.host.call(wallet, h.number(), "balance", "{}");
        h.call("subscribe", { request });
        // (The one that was held and let go of had the number 2: it was never asked for.)
        expect(h.asked()).toEqual([1, 3]);
        await turns();
    });

    it("THE LOOP OF A QUERY ANSWERED 200 THAT THE PLUGIN LETS GO OF AT ONCE does not turn: the plugin asks again at once, 200 times over, and the node was asked once; it is asked once more at each moment after a wait that doubles", async () => {
        const h = made(user);
        const wallet = h.page("tokens");
        h.host.attach(wallet);
        await turns();
        let turn = h.call("subscribe", { request });
        await turns();
        h.sockets[0].onopen!({});
        h.said({ type: "subscribed", block: 10 });
        // The node answers (200, the refusal inside); the plugin cannot read it, lets go and subscribes again at once.
        const again = () => {
            h.dropped(turn);
            turn = h.call("subscribe", { request });
        };
        h.said({ type: "result", sub: 1, block: 10, status: 200, body: refusal });
        for (let i = 0; i < 200; ++i) again();
        await turns();
        expect(h.asked()).toEqual([1]);
        expect(h.timers).toEqual([]);
        // From here the loop turns with the person: once at each moment, and not before the wait since the last turn is over.
        for (const [i, wait] of [2000, 4000, 8000, 16_000, 32_000, 60_000, 60_000].entries()) {
            await h.pass(wait - 1);
            h.host.call(wallet, h.number(), "balance", "{}");
            expect(h.asked()).toHaveLength(1 + i);
            await h.pass(1);
            h.host.call(wallet, h.number(), "balance", "{}");
            expect(h.asked()).toHaveLength(2 + i);
            h.said({ type: "result", sub: h.asked().at(-1), block: 10, status: 200, body: refusal });
            again();
        }
        // AND EACH ONE THAT WAS ASKED FOR AND DROPPED WAS STOPPED AT THE NODE (the socket is told, once for each): none stays open on it.
        expect(h.stopped()).toHaveLength(8);
    });

    it("a subscription that was answered AFTER it and KEPT is the end of the count: let go of later, the next is asked for at once; and after a new failure the wait is the first one again (2 s), not the next longer", async () => {
        const h = made(user);
        const wallet = h.page("tokens");
        h.host.attach(wallet);
        await turns();
        const first = h.call("subscribe", { request });
        await turns();
        h.sockets[0].onopen!({});
        h.said({ type: "subscribed", block: 10 });
        h.said({ type: "result", sub: 1, block: 10, status: 200, body: refusal });
        h.dropped(first);
        const second = h.call("subscribe", { request });
        await h.pass(2000);
        h.host.call(wallet, h.number(), "balance", "{}");
        // This one is of use: the plugin keeps it, and lets go of it later (its query changed).
        h.said({ type: "result", sub: 2, block: 11, status: 200, body: new TextEncoder().encode("{}") });
        await h.pass(KEPT_MS);
        h.dropped(second);
        const third = h.call("subscribe", { request });
        expect(h.asked()).toEqual([1, 2, 3]);
        // A new failure is the first again.
        h.said({ type: "result", sub: 3, block: 12, status: 200, body: refusal });
        h.dropped(third);
        h.call("subscribe", { request });
        await h.pass(2000);
        h.host.call(wallet, h.number(), "balance", "{}");
        expect(h.asked()).toEqual([1, 2, 3, 4]);
        await turns();
    });

    // AN APP WITH NO CHANNEL OF ITS OWN IN THIS HOST (host.ts `momentFor`): the plugin of profiles runs because the
    // plugin of chat, whose page is open, asks it for names. No moment is ever its own.
    /** A page of chat is open. The plugin of profiles, which has no page here, subscribes, and THE SERVICE REFUSES THE QUERY (403); it subscribes again at once. */
    const addressed = async (h: Made) => {
        const chat = h.page("chat");
        h.host.attach(chat);
        await turns();
        h.call("subscribe", { request }, "profiles");
        await turns();
        h.sockets[0].onopen!({});
        h.said({ type: "subscribed", block: 10 });
        h.said({ type: "result", sub: 1, block: 10, status: 403, body: new TextEncoder().encode("permission denied") });
        h.call("subscribe", { request }, "profiles");
        await turns();
        return chat;
    };

    it.each(MOMENTS)("AN APP WITH NO CHANNEL OF ITS OWN HERE (another app's plugin addressed its plugin): inside its wait a moment of the other app's page asks nothing; after it, when $kind there: the node is asked, once", async ({ comes }) => {
        const h = made(user);
        const chat = await addressed(h);
        await h.pass(1999);
        comes(h, chat);
        expect(h.asked()).toEqual([1]);
        await h.pass(1);
        comes(h, chat);
        expect(h.asked()).toEqual([1, 2]);
        comes(h, chat);
        expect(h.asked()).toEqual([1, 2]);
        await turns();
    });

    it("THE DOCK'S CHANNEL TO AN APP'S PLUGIN is a channel of its own: a moment of another app's page asks nothing for that app, and a call on that channel does", async () => {
        const h = made(user);
        const chat = await addressed(h);
        const dock: Channel = channelOf({ app: "profiles", shell: DOCK_APP, send: () => undefined });
        h.host.attach(dock);
        await h.pass(2000);
        h.host.call(chat, h.number(), "names", "{}");
        expect(h.asked()).toEqual([1]);
        h.host.call(dock, h.number(), "names", "{}");
        expect(h.asked()).toEqual([1, 2]);
        await turns();
    });

    it("A PLUGIN'S OWN CALL (no page's call at its root) is no moment for anyone: not another app's plugin's, and not the app's own", async () => {
        const h = made(user);
        await addressed(h);
        await h.pass(2000);
        h.call("sleep", { ms: 1 }, "chat");
        expect(h.asked()).toEqual([1]);
        h.call("sleep", { ms: 1 }, "profiles");
        expect(h.asked()).toEqual([1]);
    });
});

// THE NODE TELLS A GUEST OF BLOCKS ONLY, and closes the socket of one that asks a service's query: a guest's
// subscription to one is not sent. It used to be failed on a timer (after a second at least, then on the wait of an
// app that keeps failing), so that a plugin that asks again at once did not spin; and so a guest's plugin turned on
// the host's clock for as long as its page was open. Now the first is failed at once, and a further one is held like
// any other.
describe("nobody is signed in: a plugin's subscription to its service's query", () => {
    const WORDS = "not-signed-in: sign in to follow this live: the network tells a guest of blocks only";
    /** A guest's page of tokens is open. The plugin keeps its subscription up: it subscribes again the moment one fails (`turnsLeft` times at most, so that a loop shows as a count). */
    const guest = async (turnsLeft = 200) => {
        const h = made("");
        const wallet = h.page("tokens");
        h.host.attach(wallet);
        await turns();
        h.plugin.heard = (reply) => {
            if (reply.method === "error" && turnsLeft-- > 0) h.call("subscribe", { request });
        };
        return { h, wallet };
    };

    it("the first is failed AT ONCE, in the words, and no timer is set", async () => {
        const { h } = await guest(0);
        const first = h.call("subscribe", { request });
        expect(h.timers).toEqual([]);
        expect(h.replies).toEqual([{ id: first, method: "error", value: WORDS }]);
    });

    it("the plugin asks again at once and DOES NOT TURN: its next one is held, unanswered, however long nothing happens", async () => {
        const { h } = await guest();
        h.call("subscribe", { request });
        expect(h.replies).toHaveLength(1);
        await h.pass(DAY);
        expect(h.replies).toHaveLength(1);
    });

    it.each(MOMENTS)("AFTER THE WAIT, when $kind: the one held is failed in the same words, once, and the node is not asked it (as it never is a guest's query); the plugin's next is held again", async ({ comes }) => {
        const { h, wallet } = await guest();
        h.call("subscribe", { request });
        await h.pass(2000);
        comes(h, wallet);
        expect(h.sockets).toHaveLength(0);
        expect(h.replies.map((r) => r.value)).toEqual([WORDS, WORDS]);
        comes(h, wallet);
        expect(h.replies).toHaveLength(2);
        await turns();
    });

    it("INSIDE THE WAIT a moment fails nothing", async () => {
        const { h, wallet } = await guest();
        h.call("subscribe", { request });
        await h.pass(1999);
        h.host.call(wallet, h.number(), "balance", "{}");
        expect(h.replies).toHaveLength(1);
        await turns();
    });

    it("one of two that are held, let go of when the other is answered, is not answered", async () => {
        const { h, wallet } = await guest(0);
        const first = h.call("subscribe", { request });
        const one = h.call("subscribe", { request });
        const other = h.call("subscribe", { request });
        h.plugin.heard = (reply) => {
            if (reply.id === one) h.dropped(other);
        };
        await h.pass(2000);
        h.host.call(wallet, h.number(), "balance", "{}");
        expect(h.replies.map((r) => r.id)).toEqual([first, one]);
        await turns();
    });
});
