// @vitest-environment node
// A SUBSCRIPTION ITS PLUGIN REPLACES BY ANOTHER QUERY IS NO FAILURE (host.ts `letGo`, `due`, `sameAs`, `SHORT_ROW`).
//
// A plugin lets go of a subscription as soon as it was answered for one of two reasons, and the host cannot see
// which: the answer was no use to it (a refusal inside a GraphQL answer, status 200), and it asks THE SAME again at
// once, for ever; or the answer was of use and the plugin now follows MORE, so it opens its one subscription anew,
// wider. The first is a loop and is held for a person's moment (host-let-go.test.ts). The second was held too: SEEN
// ON A NODE, 2026-12-21, an exchange's page opened with four subscribe calls within 0.2 s, each replacing the one
// before; the second was answered and let go of at once, the third and the fourth never reached the node, and the
// page stood still for a minute, until the person's next action.
//
// THE RULE: after one its plugin let go of as soon as it was answered, ONLY THE SAME QUERY asked again by that app is
// held; a different query is passed on at once. AT THE EIGHTH SUCH IN A ROW the app's next subscriptions are held
// whatever they ask (a plugin that changes its query in every turn does not ask the node in every turn). One that
// was kept ends the row. One the node refused, and one whose query could not be made ready, hold the app's next
// ones whatever they ask, as before. No timer asks for anything.
import { frame, unpackAnswer } from "./service-fixture";
import { describe, expect, it } from "vitest";

import type { HostCall, Outcome } from "./broker";
import { type Channel, ClientHost, type HostDeps, KEPT_MS, type Payload } from "./host";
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
/** A query text that cannot be made ready, where the host has a compiler (`made({ compiler: true })`). */
const UNREADY = "{ unready }";

/**
 * A host of alice with a clock and timers the test moves, an event socket that keeps what it is sent and says what
 * the test gives it, and pages that keep what they are sent. THE PLUGIN IS PLAYED: a test makes its host calls
 * (`call`, `dropped`), says what it does when a call of its is answered (`plugin.heard`), and has it answer a page's
 * live query (`shows`), which is how a plugin shows a page what it was told. `compiler`: the host has a compiler of
 * queries, which makes nothing of a text (it goes to the node as it is) and fails `UNREADY`.
 */
const made = ({ compiler = false } = {}) => {
    let now = 1_000_000;
    const timers: { at: number; run: () => void }[] = [];
    const messages = new WeakMap<ArrayBuffer, unknown>();
    const sockets: { onopen: ((e: unknown) => void) | null; onmessage: ((e: unknown) => void) | null; sent: any[] }[] = [];
    const replies: Reply[] = [];
    const plugin: { heard?: (reply: Reply) => void } = {};
    const host = new ClientHost({
        user: "alice",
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
    // (No broker in this test: a plugin that started is listed and says nothing; a page's call is taken and not
    // answered; a page's live query is taken, and answered when the test has the plugin answer it.)
    const nothing = { log: [], outside: [], hostCalls: [], nextDeadline: 0 };
    let requests = 0;
    const taken = () => ({ ...nothing, error: null, request: ++requests });
    /** The live queries pages opened on the plugin, by the broker's numbers of them. */
    const opened: number[] = [];
    const inner = host as unknown as { start(): Promise<void>; broker: unknown; hostCall(call: HostCall): void; answer(id: number, method: string, body: string | Uint8Array): void; process(outcome: Outcome): void };
    inner.start = async () =>
        void (inner.broker = {
            listen: () => undefined,
            addPlugin: () => nothing,
            setFuelApp: () => undefined,
            call: taken,
            callShown: taken,
            live: () => {
                const outcome = taken();
                opened.push(outcome.request);
                return outcome;
            },
            cancel: () => nothing,
        });
    inner.answer = (id, method, body) => {
        const reply = { id, method, value: unpackAnswer(inner, id, method, body) };
        replies.push(reply);
        plugin.heard?.(reply);
    };
    let last = 100;
    /** The plugin makes a host call, OF ITS OWN ACCORD (no page's call is at its root: `root` 0). */
    const call = (method: string, args: unknown) => {
        const id = ++last;
        inner.hostCall({ id, from: APP, app: APP, origin: APP, root: 0, notification: false, confirm: false, method, ...frame(method, args) } as unknown as HostCall);
        return id;
    };
    /** The plugin dropped the stream of call `id`, as the broker says it: a notification with the call's own id. */
    const dropped = (id: number) =>
        inner.hostCall({ id, from: APP, app: APP, origin: APP, root: 0, notification: true, confirm: false, method: "cancelled", json: '{"unreadable":"no method cancelled"}' } as unknown as HostCall);
    /** The plugin answers the page's live query `request` (the broker's number of it) with `answer`, as of `block`. */
    const shows = (request: number, block: number, answer: Uint8Array) =>
        inner.process({ ...nothing, error: null, request: 0, outside: [{ to: `${APP}/view`, from: APP, inReplyTo: request, method: "next", json: "null", live: { block, pending: false, followed: true, answer } }] } as unknown as Outcome);
    /** The subscriptions the node was asked for so far, by their numbers. */
    const asked = () => sockets.flatMap((s) => s.sent.filter((m) => m.query).map((m) => m.query.sub as number));
    /** How often the socket was told to stop what it follows. */
    const stops = () => sockets.flatMap((s) => s.sent.filter((m) => m.unsubscribe)).length;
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
    /** The node answers subscription `sub` (status 200) with `text`, as of `block`. */
    const answers = (sub: number, block: number, text: string) => said({ type: "result", sub, block, status: 200, body: new TextEncoder().encode(text) });
    /** A page of the app, attached, that keeps what it is sent. */
    const page = async () => {
        const got: Payload[] = [];
        const channel: Channel = { app: APP, page: true, send: (payload) => void got.push(payload) };
        host.attach(channel);
        await turns();
        return { channel, got, lives: () => got.filter((p) => p.kind === "live") };
    };
    /** The socket is open and the node has said it is subscribed (after the plugin's first subscription asked for it). */
    const up = async () => {
        await turns();
        sockets[0].onopen!({});
        said({ type: "subscribed", block: 10 });
    };
    return { host, call, dropped, shows, asked, stops, pass, said, answers, page, up, plugin, sockets, timers, replies, opened };
};
type Made = ReturnType<typeof made>;

/** A request to subscribe to `text`, as a plugin makes it. */
const ask = (text: string) => ({ request: { content_type: "application/graphql", body: new TextEncoder().encode(text) } });
const LIST = ask("{ markets }");
const WIDER = ask("{ markets mine: orders }");
/** What a page was shown by a live query's answer, as text. */
const text = (payload: Payload | undefined) => (payload?.kind === "live" ? new TextDecoder().decode(payload.answer) : undefined);

/**
 * A page of the app is open and has a live query open on the plugin, WHICH IS THE LAST THING THE PERSON DID. The
 * plugin answers that query with whatever a subscription of its is answered. It subscribes to the list, the node
 * answers it, and the page is shown that. `first`: the plugin's call.
 */
const shown = async (h: Made) => {
    const view = await h.page();
    h.host.live(view.channel, 7, new Uint8Array([1]));
    await turns();
    const [query] = h.opened;
    h.plugin.heard = (reply) => {
        if (reply.method !== "next") return;
        const told = reply.value as { block: number; answer: Uint8Array };
        h.shows(query, told.block, told.answer);
    };
    const first = h.call("subscribe", LIST);
    await h.up();
    h.answers(1, 10, "the list");
    return { view, first };
};

/**
 * ONE TURN of a plugin that changes its query in every turn: it subscribes to a query of its own for turn `n`. Where
 * the node is asked for it at once (as subscription `sub`), the node answers and the plugin lets go of it at once:
 * true. Where it is held: false, and the plugin waits on it.
 */
const turn = (h: Made, n: number, sub: number) => {
    const id = h.call("subscribe", ask(`{ markets turn${n} }`));
    if (h.asked().at(-1) !== sub) return false;
    h.answers(sub, 10, `turn ${n}`);
    h.dropped(id);
    return true;
};

describe("a plugin lets go of a subscription as soon as it was answered", () => {
    it("and asks a DIFFERENT query: the node is asked for it at once, and the page is shown its answer, with no action of the person and no timer", async () => {
        const h = made();
        const { view, first } = await shown(h);
        // 100 ms after its answer the plugin replaces it by a wider one.
        await h.pass(100);
        h.dropped(first);
        h.call("subscribe", WIDER);
        expect(h.asked()).toEqual([1, 2]);
        h.answers(2, 11, "the list and my orders");
        expect(view.lives().map(text)).toEqual(["the list", "the list and my orders"]);
        expect(h.timers).toEqual([]);
    });

    it("and asks THE SAME query again: it is held, the node is not asked and the page is shown nothing more, however long; a moment of the app's page after the wait has it asked for, and its answer shown", async () => {
        const h = made();
        const { view, first } = await shown(h);
        await h.pass(100);
        h.dropped(first);
        h.call("subscribe", LIST);
        expect(h.asked()).toEqual([1]);
        expect(h.timers).toEqual([]);
        // (Inside the wait, 2 s from when it was let go of, a moment asks nothing.)
        await h.pass(1999);
        h.host.pageFront(view.channel);
        expect(h.asked()).toEqual([1]);
        await h.pass(24 * 60 * 60_000);
        expect(h.asked()).toEqual([1]);
        h.host.pageFront(view.channel);
        expect(h.asked()).toEqual([1, 2]);
        h.answers(2, 12, "the list, again");
        expect(view.lives().map(text)).toEqual(["the list", "the list, again"]);
    });

    it("THE FOUR CALLS OF AN EXCHANGE'S PAGE AS IT OPENED (seen on a node): each replaces the one before within 0.2 s; every one is asked for, every one let go of is stopped at the node, and the last stands and is answered", async () => {
        const h = made();
        await h.page();
        // The list of markets: let go of before the node answered.
        const list = h.call("subscribe", LIST);
        await h.up();
        h.dropped(list);
        // The list and the person's orders: answered, and let go of in the same turn (the page asked for a market).
        const mine = h.call("subscribe", WIDER);
        h.answers(2, 10, "the list and my orders");
        h.dropped(mine);
        // Those and the first market: answered, and let go of 0.2 s later (the address named another market).
        const one = h.call("subscribe", ask("{ markets mine: orders m1: market(id: 1) }"));
        h.answers(3, 10, "with market 1");
        await h.pass(200);
        h.dropped(one);
        // Those and the market the address named: the one the page stands on.
        const two = h.call("subscribe", ask("{ markets mine: orders m2: market(id: 2) }"));
        expect(h.asked()).toEqual([1, 2, 3, 4]);
        expect(h.stops()).toBe(3);
        h.answers(4, 10, "with market 2");
        expect(h.replies.filter((r) => r.id === two).map((r) => [r.method, new TextDecoder().decode((r.value as { answer: Uint8Array }).answer)])).toEqual([["next", "with market 2"]]);
        expect(h.timers).toEqual([]);
    });

    it("a query it let go of EARLIER in the row is the same query too: asked again after another was let go of, it is held", async () => {
        const h = made();
        await h.page();
        const list = h.call("subscribe", LIST);
        await h.up();
        h.answers(1, 10, "the list");
        h.dropped(list);
        const wider = h.call("subscribe", WIDER);
        h.answers(2, 10, "the list and my orders");
        h.dropped(wider);
        h.call("subscribe", LIST);
        expect(h.asked()).toEqual([1, 2]);
    });

    it("A PLUGIN THAT CHANGES ITS QUERY IN EVERY TURN is asked for eight times and no more: the eighth it lets go of holds its next whatever it asks, with no timer; a moment of the app's page 2 s after, and none sooner, has that one asked for, once", async () => {
        const h = made();
        const view = await h.page();
        const first = h.call("subscribe", ask("{ markets turn1 }"));
        await h.up();
        h.answers(1, 10, "turn 1");
        h.dropped(first);
        for (let n = 2; n <= 9; ++n) turn(h, n, n);
        expect(h.asked()).toEqual([1, 2, 3, 4, 5, 6, 7, 8]);
        expect(h.timers).toEqual([]);
        await h.pass(1999);
        h.host.pageFront(view.channel);
        expect(h.asked()).toEqual([1, 2, 3, 4, 5, 6, 7, 8]);
        await h.pass(1);
        h.host.pageFront(view.channel);
        h.host.pageFront(view.channel);
        expect(h.asked()).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9]);
    });

    it("one that was KEPT ends the row: after seven short-lived ones and one kept for a second, seven more short-lived ones are each asked for at once", async () => {
        const h = made();
        await h.page();
        const first = h.call("subscribe", ask("{ markets turn1 }"));
        await h.up();
        h.answers(1, 10, "turn 1");
        h.dropped(first);
        for (let n = 2; n <= 7; ++n) expect(turn(h, n, n)).toBe(true);
        // The eighth is of use: the plugin keeps it for a second, and lets go of it then (its query changed).
        const kept = h.call("subscribe", ask("{ markets kept }"));
        h.answers(8, 10, "kept");
        await h.pass(KEPT_MS);
        h.dropped(kept);
        // (Had the row not ended, the first of these was its eighth, and the second was held.)
        for (let n = 9; n <= 15; ++n) expect(turn(h, n, n)).toBe(true);
    });
});

describe("a subscription that came to nothing and that its plugin did not let go of holds the app's next ones WHATEVER THEY ASK, as before", () => {
    it("the node refused it (403): a DIFFERENT query asked next is held, and asked for at a moment of the app's page after the wait", async () => {
        const h = made();
        const view = await h.page();
        h.call("subscribe", LIST);
        await h.up();
        h.said({ type: "result", sub: 1, block: 10, status: 403, body: new TextEncoder().encode("permission denied") });
        h.call("subscribe", WIDER);
        expect(h.asked()).toEqual([1]);
        await h.pass(2000);
        expect(h.asked()).toEqual([1]);
        h.host.pageFront(view.channel);
        expect(h.asked()).toEqual([1, 2]);
    });

    it("a query could not be made ready, and while that waits for its moment the plugin lets go of another it was answered a moment ago: that changes nothing, a different query is still held", async () => {
        const h = made({ compiler: true });
        await h.page();
        const list = h.call("subscribe", LIST);
        await h.up();
        h.answers(1, 10, "the list");
        h.call("subscribe", ask(UNREADY));
        await turns();
        h.dropped(list);
        h.call("subscribe", WIDER);
        await turns();
        expect(h.asked()).toEqual([1]);
    });
});
