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
// was answered after the row's last and kept ends the row, while no call of the app's is held (host.ts
// `recordEnds`). One the node refused, and one whose query could not be made ready, hold the app's next ones
// whatever they ask, as before. No timer asks for anything.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it, vi } from "vitest";

import type { HostCall, Outcome } from "./broker";
import { BLOCK_EVENT_BIT, KIND_UI, eventOf } from "./codec";
import { NO_LIVE_UPDATES, SIGN_IN_REFUSED } from "./failure";
import { ASK_AGAIN, type Channel, ClientHost, type HostDeps, KEPT_MS, MOST_UNATTENDED, type Payload, fromHex, toHex } from "./host";
import { CLOSE_BETWEEN_HOSTS, CLOSE_BRANCH_SWITCHED } from "../socket-closes";
import { CLOSE_TOKEN_ENDED } from "../token-ended";
import * as psio from "../../../../../../external/psio/js/src/index";
import { createPql } from "./pql";
import fixture from "./pql-fixture.json";
import { memorySubscribed } from "./subscribed";
import { channelOf } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 5));

/** The block's own event as the node packs it (psibase/UiEvent.hpp `UiEventBody`), of the service the test's host numbers 1. */
const blockEventBody = (block: number) =>
    psio.record("UiEventBody", { service: psio.u64, type: psio.u64, data: psio.field(psio.bytes, { max: 2048 }) }).encodeChecked({ service: 1n, type: (BigInt(KIND_UI) << 56n) | BLOCK_EVENT_BIT, data: new Uint8Array([0xb1, block]) }) as Uint8Array;
/** The time of block 0 where a test tells the host of a head. */
const HEAD_TIME = 1766102400;

/** A smallest client plugin (wasm-module.test.ts): memory, alloc, deliver, schema, contract (it says 6), _initialize. */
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
        ...section(10, [5, ...[4, 0, 0x41, 6, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b]]),
    ]);
};

type Reply = { id: number; method: string; value: unknown };
const APP = "market";
/** Another app, where a test has two: a call, a let-go, a page and a record are `APP`'s where it names no app. */
const OTHER = "tokens";
/** A query text that cannot be made ready, where the host has a compiler (`made({ compiler: true })`). */
const UNREADY = "{ unready }";
/**
 * A query text THE COMPILER MAKES A QUERY OF ITS OWN OF, where the host has one, and whose answers the compiler READS
 * BACK for the plugin (pql.ts `Compiled`). Of the answer `OTHER_FIELDS` it says that it cannot read it (the service has
 * other field definitions than the query was compiled for); the account names of the answer `NO_NAMES` cannot be
 * loaded, which it says a turn later. Any other answer is read as it is.
 */
const READ_BACK = "{ markets makers }";
const OTHER_FIELDS = "other fields";
const NO_NAMES = "no names";
const readBack = (reply: Uint8Array) => {
    const answer = new TextDecoder().decode(reply);
    if (answer === OTHER_FIELDS) return undefined;
    return answer === NO_NAMES ? Promise.reject(new Error("the directory did not answer")) : reply;
};

/**
 * A host of alice with a clock and timers the test moves, an event socket that keeps what it is sent and says what
 * the test gives it, and pages that keep what they are sent. THE PLUGIN IS PLAYED: a test makes its host calls
 * (`call`, `dropped`), says what it does when a call of its is answered (`plugin.heard`), and has it answer a page's
 * live query (`shows`), which is how a plugin shows a page what it was told. `compiler`: the host has a compiler of
 * queries, which makes nothing of a text (it goes to the node as it is), fails `UNREADY`, and makes a query of its
 * own of `READ_BACK`, whose answers it reads back; `compiled`: the texts it was given. `pql`: the host has THIS
 * compiler instead (the one of pql.ts, where a test is of what that one asks the node). `head`: the node tells of a head. `clock`: the host's clock. `ticking`: from now the clock moves on
 * by so many ms AT EVERY READING the host makes of it (0, as it starts: it stands until the test moves it).
 * `readings`: how often the host has read the clock so far.
 */
const made = ({ compiler = false, pql = undefined as HostDeps["pql"] | undefined } = {}) => {
    let now = 1_000_000;
    let tick = 0;
    let readings = 0;
    const timers: { at: number; run: () => void }[] = [];
    const messages = new WeakMap<ArrayBuffer, unknown>();
    const sockets: { onopen: ((e: unknown) => void) | null; onmessage: ((e: unknown) => void) | null; onclose: ((e: unknown) => void) | null; sent: any[] }[] = [];
    const replies: Reply[] = [];
    const compiled: string[] = [];
    const plugin: { heard?: (reply: Reply) => void } = {};
    /** Whether a connection can be made at all: while it is down, the socket's attempt at one throws. */
    const network = { down: false };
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
        // (Asked when a connection that was lost speaks again: the chain's id is not said, and the head is 0.)
        headStamp: async () => 0,
        ...(compiler
            ? {
                  pql: {
                      compile: async (_app: string, query: string) => {
                          compiled.push(query);
                          if (query === UNREADY) throw new Error("refused: the query could not be made ready");
                          return query === READ_BACK ? { body: new TextEncoder().encode(query), read: readBack } : undefined;
                      },
                      forget: () => undefined,
                      resetNames: () => undefined,
                      displayAccounts: () => undefined,
                  },
              }
            : {}),
        ...(pql ? { pql } : {}),
        socket: {
            // A message is what the test hands over; what is sent is kept as it was given. (An event of the service
            // numbered 1 with the block event's bit, whose data is [0xb1, n], stands for the block's own event of
            // block n: `head`.)
            codec: {
                pack: (request: unknown) => request,
                unpack: (data: ArrayBuffer) => messages.get(data),
                blockEvent: (body: Uint8Array) => {
                    const data = eventOf(body)?.data;
                    return data && data[0] === 0xb1 ? { block: data[1], time: HEAD_TIME + data[1] } : undefined;
                },
            },
            accountNumber: () => 1n,
            connect: () => {
                if (network.down) throw new Error("no network");
                const socket = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [] as any[], send: (data: unknown) => void socket.sent.push(data), close: () => undefined };
                sockets.push(socket);
                return socket;
            },
        },
        now: () => {
            const read = now;
            now += tick;
            ++readings;
            return read;
        },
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
    const inner = host as unknown as { start(): Promise<void>; broker: unknown; hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void; process(outcome: Outcome): void };
    inner.start = async () =>
        void (inner.broker = {
            listen: () => undefined,
            addPlugin: () => nothing,
            call: taken,
            callShown: taken,
            live: () => {
                const outcome = taken();
                opened.push(outcome.request);
                return outcome;
            },
            cancel: () => nothing,
        });
    inner.answer = (id, method, json) => {
        const reply = { id, method, value: JSON.parse(json) };
        replies.push(reply);
        plugin.heard?.(reply);
    };
    let last = 100;
    /** The plugin of `app` makes a host call, OF ITS OWN ACCORD (no page's call is at its root: `root` 0). */
    const call = (method: string, args: unknown, app = APP) => {
        const id = ++last;
        inner.hostCall({ id, from: app, app, origin: app, root: 0, notification: false, method, json: JSON.stringify(args) } as unknown as HostCall);
        return id;
    };
    /** The plugin of `app` dropped the stream of call `id`, as the broker says it: a notification with the call's own id. */
    const dropped = (id: number, app = APP) =>
        inner.hostCall({ id, from: app, app, origin: app, root: 0, notification: true, method: "cancelled", json: '{"unreadable":"no method cancelled"}' } as unknown as HostCall);
    /** The plugin of `APP` makes these host calls IN ONE OUTCOME of the broker's, which the host carries out in one turn, one after the other. */
    const together = (...calls: [method: string, args: unknown][]) =>
        inner.process({
            ...nothing,
            error: null,
            request: 0,
            hostCalls: calls.map(([method, args]) => ({ id: ++last, from: APP, app: APP, origin: APP, root: 0, notification: false, method, json: JSON.stringify(args) })),
        } as unknown as Outcome);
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
    /** THE NODE TELLS OF A HEAD: the block's own event, which the socket's own listener hears and hands the host. */
    const head = (block: number) => said({ type: "events", sub: 0, block, time: HEAD_TIME + block, bodies: [blockEventBody(block)] });
    /** A page of `app`, attached, that keeps what it is sent. */
    const page = async (app = APP) => {
        const got: Payload[] = [];
        const channel: Channel = channelOf({ app, page: true, send: (payload) => void got.push(payload) });
        host.attach(channel);
        await turns();
        /** Each state the page was told, with its reason where it has one. */
        const states = () => got.flatMap((p) => (p.kind === "state" ? [p.state.reason ? `${p.state.status}: ${p.state.reason}` : p.state.status] : []));
        return { channel, got, lives: () => got.filter((p) => p.kind === "live"), states };
    };
    /** The socket's connection (the last that was made) is open and the node has said it is subscribed (after the plugin's first subscription asked for it). */
    const up = async () => {
        await turns();
        sockets[sockets.length - 1].onopen!({});
        said({ type: "subscribed", block: 10 });
    };
    return { host, call, dropped, together, shows, asked, stops, pass, said, answers, head, clock: () => now, ticking: (ms: number) => void (tick = ms), readings: () => readings, compiled, page, up, plugin, sockets, timers, replies, opened, network };
};
type Made = ReturnType<typeof made>;

/** A request to subscribe to `text`, as a plugin makes it. */
const ask = (text: string) => ({ request: { content_type: "application/graphql", body: toHex(new TextEncoder().encode(text)) } });
const LIST = ask("{ markets }");
const WIDER = ask("{ markets mine: orders }");
/**
 * WHAT A PAGE IS TOLD WHILE ITS APP IS HELD AT THE MOST OF ITS OWN (host.ts `UNATTENDED_REASON`), as `page().states`
 * gives it: the state, and the words a person reads.
 */
const ON_HOLD = "not live: updates are on hold: they were asked for again and again with no action here in between; act here after a short wait";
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
        const told = reply.value as { block: number; answer: string };
        h.shows(query, told.block, fromHex(told.answer));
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

/**
 * The record of `app` as the host holds it (host.ts `failedSubs`): its count, how many of its row were short-lived,
 * when it was last made (ms after `since`), and whether a moment has passed its calls on. "none": there is none.
 */
const record = (h: Made, since: number, app = APP) => {
    const kept = (h.host as unknown as { failedSubs: Map<string, { count: number; at: number; passed?: true; short: number }> }).failedSubs.get(app);
    return kept ? { count: kept.count, short: kept.short, at: kept.at - since, passed: kept.passed === true } : "none";
};
/** The calls that are held now (host.ts `held`), by their numbers. */
const held = (h: Made) => [...(h.host as unknown as { held: Map<number, unknown> }).held.keys()];
/** The subscriptions the host follows now (host.ts `subs`), by their numbers. */
const followed = (h: Made) => [...(h.host as unknown as { subs: Map<number, unknown> }).subs.keys()];
/** The count of `app` as the host holds it (host.ts `unattended`): what it handed to its socket since the app's last moment and did not take off again. */
const handed = (h: Made, app = APP) => (h.host as unknown as { unattended: Map<string, number> }).unattended.get(app) ?? 0;
/**
 * What the plugin's call `id` was told so far, in order: the text of each answer; of A NOTICE, WHICH HAS NO
 * ANSWER (a head told to one that is followed), the block it is of, as `{ notice }`; and the words of a failure.
 */
const answersOf = (h: Made, id: number) =>
    h.replies
        .filter((r) => r.id === id)
        .map((r) => {
            if (r.method !== "next") return r.value;
            const told = r.value as { block: number; answer: string | null };
            return told.answer === null ? { notice: told.block } : new TextDecoder().decode(fromHex(told.answer));
        });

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
        expect(h.replies.filter((r) => r.id === two).map((r) => [r.method, new TextDecoder().decode(fromHex((r.value as { answer: string }).answer))])).toEqual([["next", "with market 2"]]);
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

    it("one that was answered after them and KEPT ends the row: after seven short-lived ones and one kept for a second, seven more short-lived ones are each asked for at once", async () => {
        const h = made();
        await h.page();
        const first = h.call("subscribe", ask("{ markets turn1 }"));
        await h.up();
        h.answers(1, 10, "turn 1");
        h.dropped(first);
        for (let n = 2; n <= 7; ++n) expect(turn(h, n, n)).toBe(true);
        // The eighth is of use: the plugin keeps it for a second, and lets go of it then (its query changed).
        // (ANSWERED AFTER the seventh was let go of, by the host's clock: only such a one ends the row, host.ts `endsRecord`.)
        const kept = h.call("subscribe", ask("{ markets kept }"));
        await h.pass(1);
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

// WHAT ENDS AN APP'S RECORD OF SUBSCRIPTIONS THAT CAME TO NOTHING, its count and its row together (host.ts
// `recordEnds`, `endsRecord`), looked at at every head, when a subscription is let go of, and when one ends at the
// socket:
//   - ONLY A SUBSCRIPTION OF THE APP'S THAT WAS ANSWERED AFTER IT, and kept for the kept time since that answer
//     (`KEPT_MS`). Its FIRST answer, strictly later on the host's clock: an update of one that stood before, or an
//     answer the node gives such a one again, is no such answer.
//   - AND ONLY WHILE NO CALL OF THE APP'S IS HELD.
// Were any kept subscription of the app's to end it, one that stood BEFORE what came to nothing would end it at the
// next head: the wait would be no least time between two askings, the count would never grow, and a plugin that
// pauses and subscribes anew would not be held.
//
// WHERE ONE STANDS WHILE ANOTHER OF ITS APP'S COMES TO NOTHING: the event socket follows ONE query of an app, and
// one that is sent takes the place of the one before (events.ts `subscribe`). So the other is one that DOES NOT
// REACH THE NODE: its query cannot be made ready (the host has a compiler here), or it is held.
describe("what ends an app's record of subscriptions that came to nothing", () => {
    const DAY = 24 * 60 * 60_000;
    /**
     * A page of the app is open, and its plugin follows the list (`list`: that call; subscription 1): answered, and
     * it STANDS for more than the kept time. Then ANOTHER query of the app's COMES TO NOTHING: it cannot be made
     * ready. `again`: the plugin asks that one again at once, as one that keeps its subscription up does (`next`:
     * that call). `at`: the host's clock when it came to nothing.
     */
    const stoodAndFailed = async (h: Made, again = true) => {
        const view = await h.page();
        const list = h.call("subscribe", LIST);
        await h.up();
        h.answers(1, 10, "the list");
        await h.pass(KEPT_MS + 500);
        h.call("subscribe", ask(UNREADY));
        await turns();
        const next = again ? h.call("subscribe", ask(UNREADY)) : 0;
        await turns();
        return { view, list, next, at: h.clock() };
    };

    it("ONE STANDS, ANOTHER COMES TO NOTHING, AND A HEAD COMES: the record is still there and the call still held; a moment inside the wait passes nothing on; one after it does, and a head more ends nothing; it comes to nothing again: the count is 2, and the wait the doubled one", async () => {
        const h = made({ compiler: true });
        const { view, next, at } = await stoodAndFailed(h);
        h.head(11);
        const atTheHead = [record(h, at), held(h)];
        await h.pass(1999);
        h.host.pageFront(view.channel);
        await turns();
        const inside = [held(h), h.compiled.length];
        await h.pass(1);
        h.host.pageFront(view.channel);
        // (Passed on, and its query not looked at yet: a head more, and the one that stood before still ends nothing.)
        h.head(12);
        await turns();
        const after = [held(h), h.compiled.length, record(h, at)];
        const fourth = h.call("subscribe", ask(UNREADY));
        await h.pass(3999);
        h.host.pageFront(view.channel);
        await turns();
        const insideDoubled = [held(h), h.compiled.length];
        await h.pass(1);
        h.host.pageFront(view.channel);
        await turns();
        expect({ atTheHead, inside, after, insideDoubled, afterDoubled: [held(h), h.compiled.length] }).toEqual({
            atTheHead: [{ count: 1, short: 0, at: 0, passed: false }, [next]],
            inside: [[next], 2],
            after: [[], 3, { count: 2, short: 0, at: 2000, passed: false }],
            insideDoubled: [[fourth], 3],
            afterDoubled: [[], 4],
        });
    });

    it("THE PLUGIN THAT PAUSES: one stands, another comes to nothing, and heads come; with no moment the plugin asks that one anew after a pause of its own, however long: HELD, and nothing is asked for it, of the node or of the compiler", async () => {
        const h = made({ compiler: true });
        const { at } = await stoodAndFailed(h, false);
        h.head(11);
        await h.pass(DAY);
        h.head(12);
        const anew = h.call("subscribe", ask(UNREADY));
        await turns();
        expect([held(h), h.compiled.length, h.asked(), h.replies.filter((r) => r.id === anew), record(h, at)]).toEqual([[anew], 2, [1], [], { count: 1, short: 0, at: 0, passed: false }]);
    });

    it.each([
        { way: "a head comes", ends: (h: Made, _kept: number) => h.head(13) },
        { way: "its plugin lets go of it", ends: (h: Made, kept: number) => h.dropped(kept) },
    ])("WHAT DOES END IT: one of the app's that is answered AFTER it and kept for the kept time: when $way the record is gone, count and row. A head 1 ms sooner ends nothing", async ({ ends }) => {
        const h = made();
        const view = await h.page();
        h.call("subscribe", WIDER);
        await h.up();
        h.said({ type: "result", sub: 1, block: 10, status: 403, body: new TextEncoder().encode("permission denied") });
        const at = h.clock();
        const next = h.call("subscribe", WIDER);
        await h.pass(2000);
        h.host.pageFront(view.channel);
        h.answers(2, 11, "the list and my orders");
        await h.pass(KEPT_MS - 1);
        h.head(12);
        const sooner = record(h, at);
        await h.pass(1);
        ends(h, next);
        expect([sooner, record(h, at)]).toEqual([{ count: 1, short: 0, at: 0, passed: true }, "none"]);
    });

    it.each([
        { way: "a moment after the wait passes that call on", wait: 999, frees: (h: Made, view: Channel, _call: number) => h.host.pageFront(view), passed: true },
        { way: "its plugin lets go of that call", wait: 0, frees: (h: Made, _view: Channel, call: number) => h.dropped(call), passed: false },
    ])("WHILE A CALL OF THE APP'S IS HELD THE RECORD STAYS, also where one was answered after it and kept: a head ends nothing. Once $way, the record is still there in that turn, and the next head ends it. (THE HOST HAS A COMPILER HERE, AND THE CALL IS HELD BEFORE ITS QUERY IS MADE READY: the making ready stands between its passing on and its sending, so it is at the node only in a later turn. One that is held AFTER its query was made ready, and every one on a host with no compiler, is sent in the moment's own turn and takes the kept one's place, and THAT ends the record: A PASSING ON ENDS THE RECORD, below)", async ({ wait, frees, passed }) => {
        const h = made({ compiler: true });
        const view = await h.page();
        // The list is answered and let go of at once: the same query asked again is held (the record: count 1, row 1).
        const first = h.call("subscribe", LIST);
        await h.up();
        h.answers(1, 10, "the list");
        h.dropped(first);
        const at = h.clock();
        const same = h.call("subscribe", LIST);
        // ANOTHER query of the app's is asked for at once, answered 1 ms after the record was made, and kept.
        await h.pass(1);
        h.call("subscribe", WIDER);
        await turns();
        h.answers(3, 10, "the list and my orders");
        await h.pass(KEPT_MS);
        h.head(11);
        const whileHeld = [record(h, at), held(h), h.asked()];
        await h.pass(wait);
        // (IN ONE TURN from here: a call that was passed on is not at the node until its query was looked at, which
        // is a later turn; once it is sent it takes the other's place at the socket, and that one is over.)
        frees(h, view.channel, same);
        const freed = [record(h, at), held(h), h.asked()];
        h.head(12);
        expect([whileHeld, freed, record(h, at)]).toEqual([
            [{ count: 1, short: 1, at: 0, passed: false }, [same], [1, 3]],
            [{ count: 1, short: 1, at: 0, passed }, [], [1, 3]],
            "none",
        ]);
        await turns();
    });

    it("ONE THAT WAS KEPT AND DOES NOT END THE RECORD CHANGES NOTHING WHEN IT IS LET GO OF: it stood before the other came to nothing. The record is as it was, no short-lived one is counted, and a different query asked next is still held", async () => {
        const h = made({ compiler: true });
        const { list, at } = await stoodAndFailed(h, false);
        const before = record(h, at);
        await h.pass(500);
        h.dropped(list);
        const other = h.call("subscribe", WIDER);
        await turns();
        expect([before, record(h, at), held(h), h.compiled.length, h.asked()]).toEqual([
            { count: 1, short: 0, at: 0, passed: false },
            { count: 1, short: 0, at: 0, passed: false },
            [other],
            2,
            [1],
        ]);
    });

    it("AN ANSWER THE NODE GIVES AGAIN to one that stood before is no answer after it: kept for the kept time since, a head ends nothing", async () => {
        const h = made({ compiler: true });
        const { at } = await stoodAndFailed(h, false);
        await h.pass(1);
        h.answers(1, 11, "the list, again");
        await h.pass(KEPT_MS);
        h.head(12);
        expect(record(h, at)).toEqual({ count: 1, short: 0, at: 0, passed: false });
    });

    // "KEPT" IS ONE MEASURE, FROM A SUBSCRIPTION'S FIRST ANSWER (host.ts `keptLong`): where it may end a record, and
    // where it is let go of. An answer the node gives it again starts no new count.
    it("ONE THAT STOOD LONG, WAS ANSWERED AGAIN BY THE NODE A MOMENT AGO AND IS LET GO OF NOW WAS KEPT: it is no short-lived one, and the record is as it was", async () => {
        const h = made({ compiler: true });
        const { list, at } = await stoodAndFailed(h, false);
        await h.pass(500);
        h.answers(1, 11, "the list, again");
        await h.pass(1);
        h.dropped(list);
        expect(record(h, at)).toEqual({ count: 1, short: 0, at: 0, passed: false });
    });

    it("THE SAME WHERE THERE IS NO RECORD: none is made of it, and the same query asked again is asked of the node at once", async () => {
        const h = made();
        await h.page();
        const list = h.call("subscribe", LIST);
        await h.up();
        h.answers(1, 10, "the list");
        await h.pass(KEPT_MS + 500);
        h.answers(1, 11, "the list, again");
        await h.pass(1);
        h.dropped(list);
        h.call("subscribe", LIST);
        await turns();
        expect([record(h, 0), held(h), h.asked()]).toEqual(["none", [], [1, 2]]);
    });

    it("ONE ANSWERED WHEN THE HOST'S CLOCK SAYS THE VERY TIME THE OTHER CAME TO NOTHING is not answered after it: kept for the kept time, a head ends nothing", async () => {
        const h = made({ compiler: true });
        await h.page();
        h.call("subscribe", LIST);
        await h.up();
        h.call("subscribe", ask(UNREADY));
        await turns();
        const at = h.clock();
        h.answers(1, 10, "the list");
        await h.pass(KEPT_MS);
        h.head(11);
        expect(record(h, at)).toEqual({ count: 1, short: 0, at: 0, passed: false });
    });

    // TWO APPS (the socket follows one query of EACH: events.ts `subscribe`, by the service's name). The node
    // refuses the app's subscription and its plugin asks again: its record, and a held call. ANOTHER APP's list is
    // answered and let go of at once (a record of its own), and another query of that app's is answered 1 ms later
    // and kept: what ends a record. It ends THAT app's, and nothing of this app's.
    it.each([
        { way: "a head comes", ends: (h: Made, _kept: number) => h.head(11) },
        { way: "its plugin lets go of it", ends: (h: Made, kept: number) => h.dropped(kept, OTHER) },
    ])("AN APP'S RECORD IS ITS OWN: another app's subscription, answered after both records and kept, ends that app's record when $way and leaves this app's as it was; and this app's held call, still held, keeps only this app's record", async ({ ends }) => {
        const h = made();
        await h.page();
        await h.page(OTHER);
        h.call("subscribe", WIDER);
        await h.up();
        h.said({ type: "result", sub: 1, block: 10, status: 403, body: new TextEncoder().encode("permission denied") });
        const at = h.clock();
        const next = h.call("subscribe", WIDER);
        const first = h.call("subscribe", LIST, OTHER);
        await turns();
        h.answers(3, 10, "the list");
        h.dropped(first, OTHER);
        const before = [record(h, at), record(h, at, OTHER), held(h)];
        await h.pass(1);
        const kept = h.call("subscribe", WIDER, OTHER);
        await turns();
        h.answers(4, 10, "the list and my orders");
        await h.pass(KEPT_MS);
        ends(h, kept);
        expect([before, [record(h, at), record(h, at, OTHER), held(h)]]).toEqual([
            [{ count: 1, short: 0, at: 0, passed: false }, { count: 1, short: 1, at: 0, passed: false }, [next]],
            [{ count: 1, short: 0, at: 0, passed: false }, "none", [next]],
        ]);
    });

    // A HEAD TELLS THE SUBSCRIPTIONS ONE BY ONE, and a plugin that hears of it through one may let go of others
    // in that very turn. One it let go of is no longer followed: the head asks nothing of it, and it ends nothing.
    it("ONE ITS PLUGIN LET GO OF IN THE HEAD'S OWN TURN ENDS NOTHING AT THAT HEAD: the plugin follows the head too, and on hearing of it lets go of the one that was answered after the record and kept (a call is held: the record stays), and then of the held call. The record is still there after that head", async () => {
        const h = made();
        await h.page();
        // The head is followed first, so a head tells it before the others.
        const heads = h.call("subscribe", { request: { content_type: "application/x-psibase-head", body: "" } });
        // The list is answered and let go of at once: the same query asked again is held (the record: count 1, row 1).
        const first = h.call("subscribe", LIST);
        await h.up();
        h.answers(2, 10, "the list");
        h.dropped(first);
        const at = h.clock();
        const same = h.call("subscribe", LIST);
        // ANOTHER query is asked for at once, answered 1 ms after the record was made, and kept.
        await h.pass(1);
        const kept = h.call("subscribe", WIDER);
        await turns();
        h.answers(4, 10, "the list and my orders");
        await h.pass(KEPT_MS);
        h.plugin.heard = (reply) => {
            if (reply.id !== heads || reply.method !== "next") return;
            h.dropped(kept);
            h.dropped(same);
        };
        h.head(11);
        expect([record(h, at), held(h)]).toEqual([{ count: 1, short: 1, at: 0, passed: false }, []]);
    });

    // A SUBSCRIPTION THAT ENDS AT THE SOCKET (host.ts `ended`: the app's newer one took its place, the node no longer
    // keeps the blocks since its answer, the connection is gone) IS ASKED WHAT ONE LET GO OF IS ASKED: one that was
    // answered after the record and kept says the record is over when it stops being followed, whatever stopped it.
    // No other does, and none is counted as short-lived for it. Each test says, beside the record, WHAT THE NODE WAS
    // ASKED and WHAT THE PLUGIN'S CALLS WERE ANSWERED.
    const THIRD = ask("{ markets mine: orders first: market }");
    const REPLACED = "host: replaced by a newer subscription";
    /**
     * The plugin follows the head (`heads`; subscription 1). Its list (2) is answered and let go of at once: THE
     * RECORD, count 1 and a row of 1, made at `at`. `holds`: it asks the list again at once, which is held (`same`).
     * 1 ms later it asks a WIDER query (`wider`; subscription `sub`), which is answered and stands for `stands` ms.
     * `view`: the app's page.
     */
    const rowThenWider = async (h: Made, stands: number, holds = false) => {
        const view = await h.page();
        const heads = h.call("subscribe", { request: { content_type: "application/x-psibase-head", body: "" } });
        const first = h.call("subscribe", LIST);
        await h.up();
        h.answers(2, 10, "the list");
        h.dropped(first);
        const at = h.clock();
        const same = holds ? h.call("subscribe", LIST) : 0;
        await h.pass(1);
        const wider = h.call("subscribe", WIDER);
        await turns();
        const sub = h.asked().at(-1)!;
        h.answers(sub, 10, "the list and my orders");
        await h.pass(stands);
        return { view, heads, at, same, wider, sub };
    };

    it.each([
        {
            way: "on hearing of a head, in that head's own turn",
            replaces: (h: Made, heads: number) => {
                h.plugin.heard = (reply) => {
                    if (reply.id === heads && reply.method === "next") h.call("subscribe", THIRD);
                };
                h.head(11);
            },
            // (The call that follows the head: what it was told as it began, then THE HEAD'S NOTICE, which has no answer.)
            told: ["", { notice: 11 }],
        },
        { way: "of its own accord, with no head", replaces: (h: Made, _heads: number) => void h.call("subscribe", THIRD), told: [""] },
    ])("ONE THAT WAS ANSWERED AFTER THE RECORD AND KEPT IS REPLACED: its plugin subscribes to a third query $way: the record is over, the replaced call is failed as replaced, and the row's query asked again is asked of the node at once. (What the call that follows the head was told is read too: a head's notice, which has no answer, where one came)", async ({ replaces, told }) => {
        const h = made();
        const { heads, at, wider } = await rowThenWider(h, KEPT_MS);
        replaces(h, heads);
        const over = record(h, at);
        h.call("subscribe", LIST);
        await turns();
        expect([over, answersOf(h, wider), h.asked(), held(h), answersOf(h, heads)]).toEqual(["none", ["the list and my orders", REPLACED], [2, 3, 4, 5], [], told]);
    });

    it("ONE THAT IS REPLACED 1 ms BEFORE IT WAS KEPT FOR THE KEPT TIME ENDS NOTHING, and is not counted as short-lived: the record is as it was, and the row's query asked again is held, the node not asked", async () => {
        const h = made();
        const { at, wider } = await rowThenWider(h, KEPT_MS - 1);
        h.call("subscribe", THIRD);
        const again = h.call("subscribe", LIST);
        await turns();
        expect([record(h, at), answersOf(h, wider), h.asked(), held(h), answersOf(h, again)]).toEqual([
            { count: 1, short: 1, at: 0, passed: false },
            ["the list and my orders", REPLACED],
            [2, 3, 4],
            [again],
            [],
        ]);
    });

    it("ONE THAT WAS FIRST ANSWERED BEFORE THE RECORD ENDS NOTHING WHEN IT IS REPLACED, however long it was kept: a moment passes the app's held query on, which takes its place. The record is still there: the query that cannot be made ready comes to nothing a SECOND time, and a moment 2 s later is inside the doubled wait, its call unanswered", async () => {
        const h = made({ compiler: true });
        const { view, list, at } = await stoodAndFailed(h, false);
        h.call("subscribe", WIDER);
        await h.pass(2000);
        h.host.pageFront(view.channel);
        await turns();
        const replaced = [record(h, at), answersOf(h, list), h.asked()];
        h.call("subscribe", ask(UNREADY));
        await turns();
        const again = h.call("subscribe", ask(UNREADY));
        await h.pass(2000);
        h.host.pageFront(view.channel);
        await turns();
        expect([replaced, record(h, at), held(h), answersOf(h, again), h.compiled.length]).toEqual([
            [{ count: 1, short: 0, at: 0, passed: true }, ["the list", REPLACED], [1, 3]],
            { count: 2, short: 0, at: 2000, passed: false },
            [again],
            [],
            4,
        ]);
    });

    it("A KEPT ONE IS REPLACED WHILE A CALL OF THE APP'S IS HELD: it ends nothing. The record is as it was, the held call is still held and unanswered, and the row's query asked once more is held too, the node not asked", async () => {
        const h = made();
        const { at, same, wider } = await rowThenWider(h, KEPT_MS, true);
        h.call("subscribe", THIRD);
        const more = h.call("subscribe", LIST);
        await turns();
        expect([record(h, at), answersOf(h, wider), h.asked(), held(h), answersOf(h, same), answersOf(h, more)]).toEqual([
            { count: 1, short: 1, at: 0, passed: false },
            ["the list and my orders", REPLACED],
            [2, 4, 5],
            [same, more],
            [],
            [],
        ]);
    });

    // A PERSON'S MOMENT THAT PASSES A HELD CALL ON IS THE ASKING AGAIN THE RECORD WAITS FOR. With no compiler in the
    // way the call is sent in the moment's own turn; where it takes the place of one that was answered after the
    // record and kept, that one ends at the socket with nothing of the app's held, and the record is over. WHAT A
    // MOMENT PASSES ON IS NOT HELD ANY MORE, all of it, before the first of it is sent: one call held or two, alike.
    it.each([
        ["ONE call of the app's is held", false],
        ["TWO calls of the app's are held", true],
    ] as const)(
        "A PASSING ON ENDS THE RECORD (%s): a moment after the wait passes on what is held, the first of it takes the place of one that was answered after the record and kept, and the record is none. The list, answered and let go of at once again, makes a NEW record of count 1: a moment 1999 ms later passes nothing on, and one 1 ms after that does (the first wait, not the doubled one)",
        async (_calls, two) => {
            const h = made();
            const { view, at, same, wider } = await rowThenWider(h, KEPT_MS, true);
            const second = two ? h.call("subscribe", LIST) : 0;
            // (The wait is 2 s from the record: 1001 ms of it are over.)
            await h.pass(999);
            h.host.pageFront(view.channel);
            const moment = [record(h, at), answersOf(h, wider), h.asked(), held(h)];
            // The one that stands now (the last that was passed on) is answered, and let go of at once.
            h.answers(h.asked().at(-1)!, 11, "the list");
            h.dropped(two ? second : same);
            const anew = record(h, at);
            const again = h.call("subscribe", LIST);
            await h.pass(1999);
            h.host.pageFront(view.channel);
            const inside = [held(h), h.asked().length];
            await h.pass(1);
            h.host.pageFront(view.channel);
            const sent = two ? [2, 4, 3, 5] : [2, 4, 3];
            expect([moment, anew, inside, held(h), h.asked().length]).toEqual([
                ["none", ["the list and my orders", REPLACED], sent, []],
                { count: 1, short: 1, at: 2000, passed: false },
                [[again], sent.length],
                [],
                sent.length + 1,
            ]);
        },
    );

    it("ONE OF TWO HELD CALLS THAT ITS PLUGIN LETS GO OF IN THE MOMENT'S OWN TURN IS NOT PASSED ON: on hearing that the kept one was replaced (by the first that was passed on) the plugin lets go of the second, and the node is not asked for it. The first stands, and is answered", async () => {
        const h = made();
        const { view, same, wider } = await rowThenWider(h, KEPT_MS, true);
        const second = h.call("subscribe", LIST);
        h.plugin.heard = (reply) => {
            if (reply.id === wider && reply.method === "error") h.dropped(second);
        };
        await h.pass(999);
        h.host.pageFront(view.channel);
        h.answers(3, 11, "the list, again");
        expect([h.asked(), held(h), answersOf(h, same), answersOf(h, second)]).toEqual([[2, 4, 3], [], ["the list, again"], []]);
    });

    it("A PASS THAT THROWS IN THE MOMENT'S OWN TURN DOES NOT LOSE THE CALLS AFTER IT: three calls are held; the first that is passed on takes the place of the kept one, and what the plugin does on hearing of that throws. The first was sent; the two after it are held again, in their order, and the page is still told that updates are on hold. The person's next moment passes them on, and the last is answered", async () => {
        const h = made();
        const { view, wider } = await rowThenWider(h, KEPT_MS, true);
        const second = h.call("subscribe", LIST);
        const third = h.call("subscribe", LIST);
        h.plugin.heard = (reply) => {
            // (At the kept one's end. What it throws comes up through the pass that sent the first.)
            if (reply.id === wider && reply.method === "error") throw new Error("the plugin's module trapped");
        };
        await h.pass(999);
        expect(() => h.host.pageFront(view.channel)).toThrow("the plugin's module trapped");
        const thrown = [h.asked(), held(h), view.states().at(-1)];
        h.host.pageFront(view.channel);
        h.answers(6, 11, "the list, again");
        expect([thrown, h.asked(), held(h), answersOf(h, third)]).toEqual([[[2, 4, 3], [second, third], "not live: updates are on hold: act here after a short wait"], [2, 4, 3, 5, 6], [], ["the list, again"]]);
    });

    it("A PASS THAT THROWS IN A TURN THAT ENDED THE HOLD: one call is held; the moment passes it on, it takes the place of the kept one, and on hearing of that the plugin lets go of the one that was passed on, and then its module traps. Nothing of the app's is held or waited for any more: the page is told IN THAT TURN that it is live again, and the throw comes up", async () => {
        const h = made();
        const { view, same, wider } = await rowThenWider(h, KEPT_MS, true);
        h.plugin.heard = (reply) => {
            if (reply.id !== wider || reply.method !== "error") return;
            h.dropped(same);
            throw new Error("the plugin's module trapped");
        };
        await h.pass(999);
        const told = view.states().length;
        expect(() => h.host.pageFront(view.channel)).toThrow("the plugin's module trapped");
        expect([held(h), view.states().slice(told)]).toEqual([[], ["live"]]);
    });

    /** A request the event socket does not carry: the host fails its call at once. */
    const NOT_CARRIED = { request: { content_type: "text/plain", body: "" } };
    /** One of the app's was refused, so its next ones are held; and from here the plugin's module traps on any failure it hears of. */
    const refusedThenTraps = async (h: Made) => {
        h.call("subscribe", LIST);
        await h.up();
        h.said({ type: "result", sub: 1, block: 10, status: 403, body: new TextEncoder().encode("permission denied") });
        h.plugin.heard = (reply) => {
            if (reply.method === "error") throw new Error("the plugin's module trapped");
        };
    };

    it("A TURN OF THE PLUGIN'S THAT THROWS TELLS THE PAGES WHAT IT CHANGED BEFORE IT THREW: after a refusal the plugin, in one turn, subscribes again, which is held, and makes another call whose failure its module traps on. The page is told IN THAT TURN that updates are on hold, and the throw comes up", async () => {
        const h = made();
        const view = await h.page();
        await refusedThenTraps(h);
        const told = view.states().length;
        expect(() => h.together(["subscribe", WIDER], ["subscribe", NOT_CARRIED])).toThrow("the plugin's module trapped");
        expect([held(h).length, view.states().slice(told)]).toEqual([1, ["not live: updates are on hold: act here after a short wait"]]);
    });

    it("THE TURN'S OWN THROW IS THE ONE THAT COMES UP, also where telling the page throws in its turn (its channel is gone): the same turn, and what comes up is the plugin's trap, not the channel's throw", async () => {
        const h = made();
        const gone = { now: false };
        h.host.attach(
            channelOf({
                app: APP,
                page: true,
                send: () => {
                    if (gone.now) throw new Error("the page's channel is gone");
                },
            }),
        );
        await turns();
        await refusedThenTraps(h);
        gone.now = true;
        expect(() => h.together(["subscribe", WIDER], ["subscribe", NOT_CARRIED])).toThrow("the plugin's module trapped");
    });

    it("THE NODE NO LONGER KEEPS THE BLOCKS SINCE ITS ANSWER, another of the socket's ends: one that was answered after the record and kept ends the record then too, its call is failed in the socket's words, and the row's query asked again is asked of the node at once", async () => {
        const h = made();
        const { at, wider, sub } = await rowThenWider(h, KEPT_MS);
        h.said({ type: "gap", sub });
        const over = record(h, at);
        h.call("subscribe", LIST);
        await turns();
        expect([over, answersOf(h, wider), h.asked(), held(h)]).toEqual(["none", ["the list and my orders", "reset: the node no longer keeps the blocks since the answer"], [2, 3, 4], []]);
    });

    // AN END OF ALL AT ONCE: the socket ends every subscription it has, of every app, one after the other (events.ts
    // `endAll`), and the host asks EACH of them, in its turn, of ITS OWN APP's record. TWO APPS here, each with a
    // record (its list, answered and let go of at once) and a wider query that was answered 1 ms after it and kept.
    // THE FIRST APP ASKED ITS LIST AGAIN, which is held: a call of its is held, so its record STAYS. Nothing of THE
    // OTHER APP's is held: its record is OVER. The first app's is ended first: what it is asked ends nothing for
    // the one that follows.
    it.each([
        ["the connection dropped", (h: Made) => h.sockets[0].onclose!({ code: 1006, reason: "gone" }), "lost: the connection dropped (1006 gone)"],
        ["the node has no place for this host", (h: Made) => h.sockets[0].onclose!({ code: 1013, reason: "full" }), "no-place: the node is busy (full): what is shown is not live"],
        ["the node says the chain switched forks", (h: Made) => h.said({ type: "reset", block: 9 }), "reset: the chain switched forks"],
        ["the node closed the connection for another branch", (h: Made) => h.sockets[0].onclose!({ code: CLOSE_BRANCH_SWITCHED, reason: "" }), "reset: the chain switched forks"],
        ["the node no longer takes the sign-in", (h: Made) => h.sockets[0].onclose!({ code: CLOSE_TOKEN_ENDED, reason: "" }), SIGN_IN_REFUSED],
        ["the node sends this page no live updates", (h: Made) => h.sockets[0].onclose!({ code: CLOSE_BETWEEN_HOSTS, reason: "" }), NO_LIVE_UPDATES],
    ] as const)("AN END OF ALL AT ONCE (%s) ASKS EACH APP'S SUBSCRIPTION IN ITS TURN: the app that has a call held keeps its record, the other app's record is over, each of the two calls is failed in the socket's words, and of the row's query asked again by both, only the first app's is held", async (_end, ends, words) => {
        const h = made();
        await h.page();
        await h.page(OTHER);
        const lists = [h.call("subscribe", LIST), h.call("subscribe", LIST, OTHER)];
        await h.up();
        h.answers(1, 10, "the list");
        h.answers(2, 10, "the other list");
        h.dropped(lists[0]);
        h.dropped(lists[1], OTHER);
        const at = h.clock();
        const same = h.call("subscribe", LIST);
        await h.pass(1);
        const wider = [h.call("subscribe", WIDER), h.call("subscribe", WIDER, OTHER)];
        h.answers(4, 10, "the list and my orders");
        h.answers(5, 10, "the other list and my orders");
        await h.pass(KEPT_MS);
        const before = [record(h, at), record(h, at, OTHER), h.asked()];
        // (Of a page the node sends no live updates, the socket says so on the console: kept out of the run's output.)
        const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
        ends(h);
        warned.mockRestore();
        const over = [record(h, at), record(h, at, OTHER), answersOf(h, wider[0]), answersOf(h, wider[1]), answersOf(h, same)];
        const more = h.call("subscribe", LIST);
        const again = h.call("subscribe", LIST, OTHER);
        await turns();
        expect([before, over, held(h), answersOf(h, again)]).toEqual([
            [{ count: 1, short: 1, at: 0, passed: false }, { count: 1, short: 1, at: 0, passed: false }, [1, 2, 4, 5]],
            [{ count: 1, short: 1, at: 0, passed: false }, "none", ["the list and my orders", words], ["the other list and my orders", words], []],
            [same, more],
            [],
        ]);
    });

    // THE LIMIT OF THE RULE, ON ITS OWN ROAD. What ends a record is a FIRST ANSWER after it, whenever the
    // subscription was asked for: so one that was SENT BEFORE another came to nothing and is answered after it ends
    // the record once it was kept, and a plugin that asks the failed query again then is not held, with nobody there.
    it("ONE SENT BEFORE ANOTHER CAME TO NOTHING, FIRST ANSWERED AFTER IT AND KEPT, ENDS THE RECORD at a head; told of that head, the plugin asks the failed query again: it is passed on with no person's moment, made ready again, and comes to nothing again in the compiler's words", async () => {
        const h = made({ compiler: true });
        await h.page();
        // The list is sent, and not answered yet. ANOTHER query cannot be made ready: the record. The plugin does
        // not ask that one again, so no call is held.
        const list = h.call("subscribe", LIST);
        await h.up();
        h.call("subscribe", ask(UNREADY));
        await turns();
        const at = h.clock();
        const sent = [h.asked(), record(h, at)];
        // 1 ms later the node answers the list, and it stands for the kept time.
        await h.pass(1);
        h.answers(1, 10, "the list");
        await h.pass(KEPT_MS);
        let again = 0;
        h.plugin.heard = (reply) => {
            if (reply.id === list && reply.method === "next" && !again) again = h.call("subscribe", ask(UNREADY));
        };
        h.head(11);
        await turns();
        expect([sent, h.compiled, answersOf(h, again), held(h), record(h, at)]).toEqual([
            [[1], { count: 1, short: 0, at: 0, passed: false }],
            ["{ markets }", UNREADY, UNREADY],
            ["refused: the query could not be made ready"],
            [],
            { count: 1, short: 0, at: 1001, passed: false },
        ]);
    });

    // THE HOST'S OWN ENDS THAT ASK NOTHING (host.ts: the node's refusal and an answer the compiled query cannot read,
    // where the socket's answer is taken; the account names that could not be loaded, `next`; the drop of every
    // subscription with the floors, `dropFloors`). Each ends a subscription that is followed WITHOUT ASKING IT WHETHER
    // ITS APP'S RECORD IS OVER: also one that was answered after the record and kept, by which a head, a let-go or an
    // end at the socket would have ended the record. TWO OF THEM COUNT: one more that came to nothing, the record
    // made anew at that moment with its count one more. TWO COUNT NOTHING HERE: the record stands as it was (of an
    // answer that cannot be read, the app's FIRST in a row, as this one is; the second is counted: `unread`). EITHER WAY
    // the record is there and has not been passed on, so what the plugin subscribes to again is held; and the
    // person's next moment after the record's wait passes it on (2 s from a record of count 1, 4 s from one of
    // count 2): nothing is left held that no moment lifts.
    //
    // THE ROAD: the plugin's query (`READ_BACK`; subscription 1) is sent and not answered yet; another cannot be made
    // ready (THE RECORD, count 1, which holds every next one; the plugin does not ask that one again, so no call is
    // held); 1 ms later the node answers the first, which stands for the kept time. Then the end comes. `wait`: from
    // the end until the record's wait is over.
    it.each([
        [
            "THE NODE REFUSES IT (403): one more that came to nothing, the record made anew with the count 2",
            (h: Made) => h.said({ type: "result", sub: 1, block: 11, status: 403, body: new TextEncoder().encode("permission denied") }),
            "refused: the node refused the query (403): permission denied",
            { count: 2, short: 0, at: 1001, passed: false },
            4000,
        ],
        [
            "THE ACCOUNT NAMES OF A LATER ANSWER CANNOT BE LOADED: one more that came to nothing, the record made anew with the count 2",
            (h: Made) => h.answers(1, 11, NO_NAMES),
            "refused: the account names for this subscription could not be loaded",
            { count: 2, short: 0, at: 1001, passed: false },
            4000,
        ],
        [
            "A LATER ANSWER THE COMPILED QUERY CANNOT READ, the app's first such in a row: nothing is counted, the record stands as it was",
            (h: Made) => h.answers(1, 11, OTHER_FIELDS),
            "refused: the service has other field definitions than the query was compiled for: subscribe again",
            { count: 1, short: 0, at: 0, passed: false },
            999,
        ],
        [
            "THE NODE'S CHAIN IS ANOTHER, and every subscription is dropped with the floors: nothing is counted, the record stands as it was",
            (h: Made) => h.host.chainIs("beef"),
            "reset: the node's chain is beef, not the one this page was following",
            { count: 1, short: 0, at: 0, passed: false },
            999,
        ],
    ] as const)(
        "AN END OF THE HOST'S OWN ASKS NOTHING OF THE RECORD, also where it ends one that was answered after the record and kept. %s. The call is failed in the host's words; the same query asked again is held, neither made ready nor asked of the node; a moment 1 ms before the record's wait is over passes nothing on, and one at its end does",
        async (_end, ends, words, after, wait) => {
            const h = made({ compiler: true });
            const view = await h.page();
            const first = h.call("subscribe", ask(READ_BACK));
            await h.up();
            h.call("subscribe", ask(UNREADY));
            await turns();
            const at = h.clock();
            await h.pass(1);
            h.answers(1, 10, "the list");
            await h.pass(KEPT_MS);
            ends(h);
            await turns();
            const ended = [record(h, at), answersOf(h, first)];
            const again = h.call("subscribe", ask(READ_BACK));
            await turns();
            const asksAgain = [held(h), h.compiled.length, h.asked()];
            await h.pass(wait - 1);
            h.host.pageFront(view.channel);
            await turns();
            const inside = [held(h), h.compiled.length, h.asked()];
            await h.pass(1);
            h.host.pageFront(view.channel);
            await turns();
            expect([ended, asksAgain, inside, [held(h), h.compiled.length, h.asked()]]).toEqual([
                [after, ["the list", words]],
                [[again], 2, [1]],
                [[again], 2, [1]],
                [[], 3, [1, 3]],
            ]);
        },
    );

    // A LET-GO IS JUDGED BY ONE READING OF THE CLOCK (host.ts `letGo`): whether the one let go of ends the record,
    // whether it was kept, and when the record is made. Read once for each, the kept time could be over between two
    // readings: such a one was then kept, so not counted, and yet had not ended the record it was answered after.
    //
    // THE TEST STANDS ON HOW OFTEN THE CLOCK IS READ, AND SAYS SO: the clock moves on at every reading, so the one
    // reading that judges is the FIRST the host makes on the let-go's road. A reading added on that road BEFORE
    // `letGo` moves the judging one on by 1 ms: the one let go of is then kept, and ends the record. That is red
    // here in the count of readings first (2, not 1), which is what names it; so is a second reading inside `letGo`.
    it("ONE THAT WAS ANSWERED AFTER THE RECORD IS LET GO OF 1 ms BEFORE THE KEPT TIME, WHILE THE CLOCK MOVES ON BY 1 ms AT EVERY READING: the host reads the clock ONCE for the let-go, and by that one reading it was not kept. It is counted as short-lived, the record made at that reading, and its query asked again is held, the node not asked", async () => {
        const h = made();
        const { at, wider } = await rowThenWider(h, KEPT_MS - 1);
        const before = h.readings();
        h.ticking(1);
        h.dropped(wider);
        h.ticking(0);
        const read = h.readings() - before;
        const again = h.call("subscribe", WIDER);
        await turns();
        expect([read, record(h, at), h.asked(), held(h), answersOf(h, again)]).toEqual([1, { count: 1, short: 2, at: 1000, passed: false }, [2, 3], [again], []]);
    });
});

// A SUBSCRIBE WHOSE QUERY IS BEING MADE READY (host.ts `readying`): GraphQL text, for a host that has a compiler, is
// made ready before anything is sent, which takes a turn or more. The call is open meanwhile, and its plugin may let
// go of it. WHEN THE MAKING READY SETTLES FOR A CALL ITS PLUGIN LET GO OF, NOTHING MORE IS DONE FOR IT: where it
// failed, nothing is counted and no record is made (nobody waits for that query); where it succeeded, nothing is sent
// to the node and nothing is followed (it would be followed with nobody to hear it, and nothing would stop it). One
// whose plugin still waits is failed and counted, or sent and followed, as ever.
//
// THE SAME FOR EVERY WAIT BETWEEN A SUBSCRIBE CALL AND ITS SENDING, AND FOR EVERY WAY NOBODY WAITS ANY MORE: the
// floor's wait (a host that was told of the person's own transaction of a moment ago asks for nothing until the
// node's head is seen there), and a call of an INSTANCE THAT IS OVER (the app's plugin was started anew). When such
// a wait is over for a call nobody waits for, nothing is sent, nothing is followed, nothing is held and nothing is
// counted for the instance that follows.
describe("a subscribe that is still on its way to the socket (its query being made ready, or the floor awaited) when nobody waits for it any more", () => {
    /** The subscribe calls that are on their way to the socket now (host.ts `readying`). */
    const readying = (h: Made) => [...(h.host as unknown as { readying: Map<number, string> }).readying.keys()];
    /** The calls that were held, are passed on and are not answered (host.ts `passedOn`). */
    const passedOn = (h: Made) => [...(h.host as unknown as { passedOn: Map<number, string> }).passedOn.keys()];
    /** The instance of the app's plugin is over, as where the host starts its plugin anew: what it held for the instance is dropped. */
    const instanceOver = (h: Made) => (h.host as unknown as { instanceOver(app: string): void }).instanceOver(APP);
    /** THE FLOOR, where a test has one: the block of the person's own transaction of a moment ago, above what the node was seen at. */
    const FLOOR = 50;
    /**
     * A page of the app is open and its plugin follows the list (`first`; subscription 1, answered at block 10). The
     * host is told of the floor, and the plugin subscribes to `request` (`waits`; subscription 2): the floor is
     * awaited for it, and nothing is sent.
     */
    const awaited = async (h: Made, request = WIDER) => {
        const view = await h.page();
        const first = h.call("subscribe", LIST);
        await h.up();
        h.answers(1, 10, "the list");
        h.host.notBelow(FLOOR);
        const waits = h.call("subscribe", request);
        await turns();
        return { view, first, waits };
    };
    /** The node's head is seen at the floor, and the floor's wait is over. */
    const reached = async (h: Made) => {
        h.head(FLOOR);
        await h.pass(ASK_AGAIN.ms);
    };
    /** A page of the app is open and its plugin follows the head (subscription 1): the socket is up, so what is sent is sent at once. */
    const headUp = async (h: Made) => {
        await h.page();
        h.call("subscribe", { request: { content_type: "application/x-psibase-head", body: "" } });
        await h.up();
    };

    it.each([
        [
            "ITS PLUGIN LET GO OF IT meanwhile: nothing is counted and no record is made, the call is answered nothing, and another query asked next is made ready and asked of the node at once",
            true,
        ],
        ["its plugin still waits: it is counted, the call is failed in the compiler's words, and another query asked next is held, neither made ready nor asked of the node", false],
    ] as const)("THE MAKING READY FAILS, and %s", async (_what, letsGo) => {
        const h = made({ compiler: true });
        await headUp(h);
        const at = h.clock();
        const call = h.call("subscribe", ask(UNREADY));
        const making = readying(h);
        if (letsGo) h.dropped(call);
        await turns();
        const next = h.call("subscribe", LIST);
        await turns();
        expect([making, readying(h), record(h, at), answersOf(h, call), held(h), h.compiled, h.asked()]).toEqual(
            letsGo ? [[call], [], "none", [], [], [UNREADY, "{ markets }"], [3]] : [[call], [], { count: 1, short: 0, at: 0, passed: false }, ["refused: the query could not be made ready"], [next], [UNREADY], []],
        );
    });

    it.each([
        ["ITS PLUGIN LET GO OF IT meanwhile: the node is sent nothing, and nothing but the head is followed", true],
        ["its plugin still waits: the node is sent its query, and it is followed", false],
    ] as const)("THE MAKING READY SUCCEEDS, and %s", async (_what, letsGo) => {
        const h = made({ compiler: true });
        await headUp(h);
        const call = h.call("subscribe", LIST);
        const making = readying(h);
        if (letsGo) h.dropped(call);
        await turns();
        expect([making, readying(h), h.compiled, h.asked(), followed(h)]).toEqual(letsGo ? [[call], [], ["{ markets }"], [], [1]] : [[call], [], ["{ markets }"], [2], [1, 2]]);
    });

    it("ONE THAT WAS HELD, IS PASSED ON AND IS BEING MADE READY (waited for as passed on and as on its way, both at once) and that its plugin lets go of then: it is neither any more, and when the making ready succeeds the node is sent nothing and nothing but the head is followed", async () => {
        const h = made({ compiler: true });
        const view = await h.page();
        h.call("subscribe", { request: { content_type: "application/x-psibase-head", body: "" } });
        await h.up();
        // (A query that cannot be made ready comes to nothing: the list, asked next, is held before it is made ready.)
        h.call("subscribe", ask(UNREADY));
        await turns();
        const call = h.call("subscribe", LIST);
        await h.pass(2000);
        h.host.pageFront(view.channel);
        const making = [held(h), passedOn(h), readying(h)];
        h.dropped(call);
        await turns();
        expect([making, passedOn(h), readying(h), h.compiled, h.asked(), followed(h)]).toEqual([[[], [call], [call]], [], [], [UNREADY, "{ markets }"], [], [1]]);
    });

    it("THE FLOOR IS AWAITED FOR A CALL ITS PLUGIN LETS GO OF, and the app has no record: when the node is seen at the floor the plugin subscribes to a newer query, which is asked of the node at once; when the wait is over NOTHING IS SENT for the call that was let go of, and the newer one is followed still, not replaced", async () => {
        const h = made();
        const { waits } = await awaited(h);
        const waiting = readying(h);
        h.dropped(waits);
        h.head(FLOOR);
        const newer = h.call("subscribe", ask("{ markets newer }"));
        await h.pass(ASK_AGAIN.ms);
        expect([waiting, readying(h), h.asked(), followed(h), answersOf(h, newer), answersOf(h, waits)]).toEqual([[waits], [], [1, 3], [3], [], []]);
    });

    it("THE FLOOR IS AWAITED FOR A CALL ITS PLUGIN LETS GO OF, and the app has a record that holds that query (the list, answered and let go of at once): when the wait is over NOTHING IS HELD and the page is told nothing. So the record ends as it would: a wider query, answered after the record and kept, ends it at a head", async () => {
        const h = made();
        const { view, first, waits } = await awaited(h, LIST);
        const at = h.clock();
        h.dropped(first);
        const told = view.states().length;
        h.dropped(waits);
        await reached(h);
        const over = [held(h), view.states().slice(told), record(h, at)];
        h.call("subscribe", WIDER);
        h.answers(3, FLOOR, "the list and my orders");
        await h.pass(KEPT_MS);
        h.head(FLOOR + 1);
        expect([over, h.asked(), record(h, at)]).toEqual([[[], [], { count: 1, short: 1, at: 0, passed: false }], [1, 3], "none"]);
    });

    it.each([
        ["ITS QUERY IS BEING MADE READY, which then succeeds: the node is sent nothing and nothing is followed", true, LIST],
        ["ITS QUERY IS BEING MADE READY, which then fails: nothing is counted for the instance that follows, no record is made and the call of the instance that is gone is answered nothing", true, ask(UNREADY)],
        ["THE FLOOR IS AWAITED FOR IT, and then the node is seen there: the node is sent nothing and nothing is followed", false, WIDER],
    ] as const)("THE INSTANCE OF THE APP'S PLUGIN IS OVER WHILE A SUBSCRIBE CALL OF ITS IS ON ITS WAY: %s", async (_what, compiler, request) => {
        const h = made({ compiler });
        const at = h.clock();
        let call: number;
        if (compiler) {
            await headUp(h);
            call = h.call("subscribe", request);
        } else call = (await awaited(h, request)).waits;
        const asked = h.asked();
        const onItsWay = readying(h);
        instanceOver(h);
        if (compiler) await turns();
        else await reached(h);
        expect([onItsWay, readying(h), h.asked(), followed(h), record(h, at), answersOf(h, call)]).toEqual([[call], [], asked, [], "none", []]);
    });
});

// AN ANSWER THE COMPILED QUERY CANNOT READ (host.ts `unread`): the service says it has other field definitions than
// the query was compiled for. The host forgets the schema it held and fails the call; a plugin that keeps its
// subscription up subscribes again at once, and for that one the schema is asked for anew and the query compiled
// anew. THE FIRST SUCH ANSWER GOES FREE: that is how a service that changed its fields is read again, and it puts
// no page of it on hold. THE SECOND IN A ROW IS COUNTED like one the node refused: the app's next subscriptions are
// held for the person's moment after the wait. Without that the node was asked for the schema and for the query
// in every turn, with nothing to end it. "IN A ROW" IS OF THE APP, whatever the query: the schema that heals is
// the service's. An answer of the app's that is read ends the row.
//
// THE COMPILER IS THE ONE OF pql.ts, with the schemas of its fixture (pql-fixture.json): what the test counts is
// what that one asks the node (`fetched`: how often the service's schema was asked for).
describe("an answer the compiled query cannot read", () => {
    const THING = "{ thing(id: 7) { id } }";
    const BIG = "{ thing(id: 7) { id big } mine }";
    /** The service's word that it has other field definitions than the query was compiled for (pql.ts `otherSchema`). */
    const OTHER_DEFINITIONS = new Uint8Array([2]);
    const UNREAD = "refused: the service has other field definitions than the query was compiled for: subscribe again";
    /** The service's answer to `THING` as compiled for the schema it publishes after its upgrade, and what the plugin is given of it. */
    const upgraded = fixture.cases.find((c) => c.text === THING && c.json !== null)!;
    /**
     * A host with the compiler of pql.ts for the fixture's service. `site.publishes`: the schema the service's site has
     * now; `site.fetched`: how often the host asked for it. THE PLUGIN KEEPS ITS SUBSCRIPTION UP: failed, it subscribes
     * again at once, to the next of `texts` in turn (`again`: those calls).
     */
    const served = (texts: string[]) => {
        const site = { publishes: "root" as "root" | "upgraded", fetched: 0 };
        const h: Made = made({
            pql: createPql({
                now: () => h.clock(),
                schema: async () => {
                    ++site.fetched;
                    return fromHex(fixture[site.publishes]);
                },
                post: async () => {
                    throw new Error("nothing is read in this test");
                },
            }),
        });
        const again: number[] = [];
        h.plugin.heard = (reply) => {
            if (reply.method === "error") again.push(h.call("subscribe", ask(texts[again.length % texts.length])));
        };
        return { h, site, again };
    };
    /** The node answers subscription `sub` (status 200) with `body`, and the host's turns that follow are over. */
    const answered = async (h: Made, sub: number, block: number, body: Uint8Array) => {
        h.said({ type: "result", sub, block, status: 200, body });
        await turns();
    };

    it("ONE THAT CANNOT BE READ, THEN ONE THAT IS READ (the service was upgraded): no record is made and nothing is held; the subscribe again goes on at once, with the schema asked for anew, and is answered", async () => {
        const { h, site, again } = served([THING]);
        await h.page();
        const first = h.call("subscribe", ask(THING));
        await h.up();
        site.publishes = "upgraded";
        await answered(h, 1, 10, OTHER_DEFINITIONS);
        const anew = [record(h, 0), held(h), h.asked(), site.fetched];
        await answered(h, 2, 11, fromHex(upgraded.answer));
        expect([anew, answersOf(h, first), answersOf(h, again[0]), record(h, 0), held(h), again.length]).toEqual([["none", [], [1, 2], 2], [UNREAD], [upgraded.json], "none", [], 1]);
    });

    it("TWO IN A ROW, PER APP (the second is of ANOTHER query of the app's): the second is counted like a refusal. The app's next subscribe is held: the node is asked no third time, and for the schema no third time. A moment after the wait has it asked for; a third in a row is counted on top (count 2, the doubled wait)", async () => {
        const { h, site, again } = served([BIG, THING]);
        const view = await h.page();
        h.call("subscribe", ask(THING));
        await h.up();
        const at = h.clock();
        // The service goes on answering so, whatever is compiled for it. (EIGHT ROUNDS ARE ALLOWED: a host that
        // holds nothing ends here, red, and not never. A round answers the newest subscription, if the node was
        // asked for one since the round before.)
        for (let round = 1; round <= 8 && h.asked().length === round; ++round) await answered(h, round, 10, OTHER_DEFINITIONS);
        const two = [h.asked(), site.fetched, record(h, at), held(h), answersOf(h, again[0])];
        await h.pass(2000);
        h.host.pageFront(view.channel);
        await turns();
        const moment = [h.asked(), site.fetched, held(h)];
        await answered(h, 3, 11, OTHER_DEFINITIONS);
        expect([two, moment, h.asked(), site.fetched, record(h, at), held(h)]).toEqual([
            [[1, 2], 2, { count: 1, short: 0, at: 0, passed: false }, [again[1]], [UNREAD]],
            [[1, 2, 3], 3, []],
            [1, 2, 3],
            3,
            { count: 2, short: 0, at: 2000, passed: false },
            [again[2]],
        ]);
    });

    it("ONE THAT CANNOT BE READ, ONE THAT IS READ, ONE THAT CANNOT BE READ: the one that was read ended the row, so the last is the first of a new one. No record is made, nothing is held, and the subscribe again goes on at once", async () => {
        const { h, site, again } = served([THING]);
        await h.page();
        h.call("subscribe", ask(THING));
        await h.up();
        site.publishes = "upgraded";
        await answered(h, 1, 10, OTHER_DEFINITIONS);
        await answered(h, 2, 11, fromHex(upgraded.answer));
        // (The node answers the one that stands again, and this time it cannot be read.)
        await answered(h, 2, 12, OTHER_DEFINITIONS);
        expect([record(h, 0), held(h), h.asked(), site.fetched, answersOf(h, again[0]), again.length]).toEqual(["none", [], [1, 2, 3], 3, [upgraded.json, UNREAD], 2]);
    });

    it("ONE THAT IS READ, ONE THAT CANNOT BE READ, AGAIN AND AGAIN, with no moment of the person's: no two are in a row, so none is counted like a refusal; BUT EACH SUBSCRIBE AGAIN IS ONE MORE HANDED ON, and with `MOST_UNATTENDED` of them handed on the next is held: neither is the schema asked for nor the node, and the page is told why", async () => {
        const { h, site, again } = served([THING]);
        site.publishes = "upgraded";
        const view = await h.page();
        h.call("subscribe", ask(THING));
        await h.up();
        const at = h.clock();
        // A round: the node answers the newest subscription, which is read; it answers it again, and that cannot be
        // read; the plugin subscribes again. (EIGHT ROUNDS MORE THAN THE FIGURE ARE ALLOWED: a host that holds
        // nothing ends there, red, and not never. A round is made if the node was asked since the round before.)
        for (let round = 1; round <= MOST_UNATTENDED + 8 && h.asked().length === round; ++round) {
            await answered(h, round, 10, fromHex(upgraded.answer));
            await answered(h, round, 11, OTHER_DEFINITIONS);
        }
        expect([h.asked().length, site.fetched, record(h, at), held(h), view.states().at(-1)]).toEqual([
            MOST_UNATTENDED,
            MOST_UNATTENDED,
            { count: 1, short: 0, at: 0, passed: false },
            [again[MOST_UNATTENDED - 1]],
            ON_HOLD,
        ]);
    }, 60_000);
});

// A MOST OF ITS OWN FOR AN APP'S SUBSCRIBES THAT NOBODY ACTED FOR (host.ts `MOST_UNATTENDED`, `unattended`, `due`).
//
// The host counts, for each app, the subscribe queries it hands to its socket since the person's last moment for
// that app. EACH HANDING COUNTS ONE, whatever becomes of it (kept, refused, let go of, replaced, lost with a
// connection that carried it) and whatever the socket does with it (sent at once, sent when a connection opens,
// replaced or let go of before one opened). ONE THING TAKES ONE OFF AGAIN: a subscription whose query no connection
// carried, where the socket ends its subscriptions together (with a connection, with an attempt at one, or at the
// node's reset notice on a probe's connection; the node was asked nothing for it); never below nought. One that is
// held counts nothing, and a subscription to the head counts nothing. WITH THE COUNT AT THE FIGURE ONE MORE IS NOT
// HANDED ON: the app is held as after a refusal, by the same record, the same wait and the same moment, whatever its
// next ones ask, and its pages are told so in words of their own. A MOMENT OF THE APP SETS THE COUNT TO NOUGHT,
// inside a wait or not, and NOTHING ELSE DOES: not a clock, not a head, not an answer, not the end of the plugin's
// instance. What a moment passes on is counted from nought.
//
// So every way a plugin has of having the node asked again and again with nobody acting ends at the figure; a node
// that cannot be reached holds no plugin that subscribes again once at each attempt that fails; and a plugin that
// opens its one subscription anew a few times as its page opens is nowhere near the figure.
//
// EVERY TEST NAMES THE FIGURE BY THE CONSTANT. One test holds the constant to the file the figure is written in.
describe("an app's subscribes that are handed to the socket with no moment of the person's in between", () => {
    const DAY = 24 * 60 * 60_000;
    const HOUR = 60 * 60_000;
    const REPLACED = "host: replaced by a newer subscription";
    /** What an attempt at a connection, or a connection, ends with where the test has it dropped. */
    const GONE = { code: 1006, reason: "gone" };
    /** What a subscription ends with at that close. */
    const LOST = "lost: the connection dropped (1006 gone)";
    /** The plugin of `app` opens its one subscription anew, wider: its `n`th query. (Each takes the place of the one before at the socket.) */
    const widens = (h: Made, n: number, app = APP) => h.call("subscribe", ask(`{ markets part${n} }`), app);
    /** It does so `times` times IN ONE TURN, from its `from`th query on: those calls. */
    const widened = (h: Made, from: number, times: number, app = APP) => Array.from({ length: times }, (_, i) => widens(h, from + i, app));

    it("THE FIGURE IS THE ONE WRITTEN IN THE FILE, for every host that keeps such a count: `MOST_UNATTENDED` is `mostUnattended` of rust/psicl/tests/data/hold-figures.json, a number as text; and it stands above the row of the floor's wait, `ASK_AGAIN.times` and one more", () => {
        const figures = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../rust/psicl/tests/data/hold-figures.json"), "utf8")) as { mostUnattended: string };
        expect(String(MOST_UNATTENDED)).toBe(figures.mostUnattended);
        expect(MOST_UNATTENDED).toBeGreaterThan(ASK_AGAIN.times + 1);
    });

    it("A NEWER SUBSCRIPTION HAS TAKEN THE OLDER ONE'S PLACE BEFORE THE OLDER ONE'S PLUGIN HEARS OF IT: a plugin that subscribes again, ONCE, on hearing that its subscription was replaced: the node is asked for the three in the order they were made, only the last is followed, each of the two before it was told that a newer one took its place, and the node's answer goes to the last", async () => {
        const h = made();
        await h.page();
        const first = h.call("subscribe", LIST);
        await h.up();
        const again: number[] = [];
        h.plugin.heard = (reply) => {
            if (reply.method !== "error" || again.length > 0) return;
            // (Noted before the call is made: this one is replaced in its turn, and the plugin asks no third time.)
            again.push(0);
            again[0] = h.call("subscribe", ask("{ markets third }"));
        };
        const second = h.call("subscribe", WIDER);
        h.answers(3, 10, "the third");
        expect([h.asked(), followed(h), answersOf(h, first), answersOf(h, second), answersOf(h, again[0])]).toEqual([[1, 2, 3], [3], [REPLACED], [REPLACED], ["the third"]]);
    });

    it.each([
        ["THE CONNECTION IS OPEN: each one is asked of the node", true],
        ["NO CONNECTION IS OPEN YET: none of them reaches the node, and each counts all the same; the one that is listed last is asked when the connection opens", false],
    ] as const)(
        "TWO SUBSCRIPTIONS OF ONE APP, EACH ASKED AGAIN AT ONCE WHEN ITS PLUGIN HEARS THAT IT WAS REPLACED, END AT THE FIGURE. %s. With `MOST_UNATTENDED` handed on the next is held, no record but the one made there, and the page is told why in words of its own. A moment inside the wait passes nothing on; one after it does, and the road ends at the figure again (count 2); a day and a head pass nothing on",
        async (_what, open) => {
            const h = made();
            const view = await h.page();
            // THE PLUGIN keeps two subscriptions up, the list and the wider one in turn: told that one was replaced,
            // it asks for the other again at once. (`allowed`: A HOST THAT HOLDS NOTHING ENDS THERE, red, and not
            // never. `calls`: its calls in the order they were made; a call is answered before `h.call` returns, so
            // its place is taken first.)
            const calls: number[] = [];
            let allowed = MOST_UNATTENDED + 8;
            const next = () => {
                const mine = calls.push(0) - 1;
                calls[mine] = h.call("subscribe", mine % 2 ? WIDER : LIST);
            };
            h.plugin.heard = (reply) => {
                if (reply.method === "error" && reply.value === REPLACED && calls.length < allowed) next();
            };
            next();
            if (open) await h.up();
            const at = h.clock();
            next();
            const atTheFigure = [h.asked().length, calls.length, held(h), followed(h), record(h, at)];
            if (!open) await h.up();
            const told = view.states().at(-1);
            await h.pass(1999);
            h.host.pageFront(view.channel);
            const inside = [h.asked().length, calls.length];
            await h.pass(1);
            allowed = 2 * MOST_UNATTENDED + 8;
            h.host.pageFront(view.channel);
            const again = [h.asked().length, calls.length, held(h), followed(h), record(h, at)];
            await h.pass(DAY);
            h.head(11);
            // (Where no connection was open, the node was asked for one of the first `MOST_UNATTENDED`: the last listed.)
            const reached = open ? MOST_UNATTENDED : 1;
            expect({ atTheFigure, told, inside, again, later: [h.asked().length, calls.length] }).toEqual({
                atTheFigure: [open ? MOST_UNATTENDED : 0, MOST_UNATTENDED + 1, [calls[MOST_UNATTENDED]], [MOST_UNATTENDED], { count: 1, short: 0, at: 0, passed: false }],
                told: ON_HOLD,
                inside: [reached, MOST_UNATTENDED + 1],
                again: [reached + MOST_UNATTENDED, 2 * MOST_UNATTENDED + 1, [calls[2 * MOST_UNATTENDED]], [2 * MOST_UNATTENDED], { count: 2, short: 0, at: 2000, passed: false }],
                later: [reached + MOST_UNATTENDED, 2 * MOST_UNATTENDED + 1],
            });
        },
    );

    it("A PLUGIN THAT SUBSCRIBES AND LETS GO OF IT BEFORE ANY ANSWER, AGAIN AND AGAIN, ENDS AT THE FIGURE: `MOST_UNATTENDED` are asked of the node, the next is held and the page is told why. It goes on so, letting go of the one that is held and subscribing again: nothing more is asked of the node, and the one record is not made anew", async () => {
        const h = made();
        const view = await h.page();
        let last = h.call("subscribe", LIST);
        await h.up();
        const at = h.clock();
        // (EIGHT MORE THAN THE FIGURE ARE ALLOWED: a host that holds nothing ends there, red, and not never.)
        for (let n = 2; n <= MOST_UNATTENDED + 8 && held(h).length === 0; ++n) {
            h.dropped(last);
            last = h.call("subscribe", LIST);
        }
        const atTheFigure = [h.asked().length, h.stops(), held(h), record(h, at), view.states().at(-1)];
        for (let n = 0; n < 8; ++n) {
            h.dropped(last);
            last = h.call("subscribe", LIST);
        }
        expect([atTheFigure, h.asked().length, held(h), record(h, at)]).toEqual([
            [MOST_UNATTENDED, MOST_UNATTENDED, [last - 8], { count: 1, short: 0, at: 0, passed: false }, ON_HOLD],
            MOST_UNATTENDED,
            [last],
            { count: 1, short: 0, at: 0, passed: false },
        ]);
    });

    it("THE HONEST WIDENING PLUGIN IS NOT HELD: its one subscription opened anew and wider, AS OFTEN AS THE FIGURE in one turn, with no moment in between: every one is asked of the node, nothing is held, no record is made, the page is told nothing, and the last is answered", async () => {
        const h = made();
        const view = await h.page();
        const first = widens(h, 1);
        await h.up();
        const told = view.states().length;
        const calls = [first, ...widened(h, 2, MOST_UNATTENDED - 1)];
        h.answers(MOST_UNATTENDED, 10, "all of it");
        expect([h.asked().length, held(h), record(h, 0), view.states().slice(told), followed(h), answersOf(h, calls[MOST_UNATTENDED - 1])]).toEqual([MOST_UNATTENDED, [], "none", [], [MOST_UNATTENDED], ["all of it"]]);
    });

    it.each([
        ["with no record of the app's", false],
        ["INSIDE A WAIT (the last of them was answered and let go of at once: the same query asked again is held, and the moment passes nothing on)", true],
    ] as const)("A MOMENT OF THE PERSON'S SETS THE COUNT TO NOUGHT, %s: the figure less one are handed on, a moment, the figure less one again: every one is asked of the node and nothing is held", async (_what, inside) => {
        const h = made();
        const view = await h.page();
        const first = widens(h, 1);
        await h.up();
        const at = h.clock();
        const calls = [first, ...widened(h, 2, MOST_UNATTENDED - 2)];
        if (inside) {
            h.answers(MOST_UNATTENDED - 1, 10, "so far");
            h.dropped(calls[MOST_UNATTENDED - 2]);
        }
        h.host.pageFront(view.channel);
        widened(h, MOST_UNATTENDED, MOST_UNATTENDED - 1);
        expect([h.asked().length, held(h), record(h, at)]).toEqual([2 * (MOST_UNATTENDED - 1), [], inside ? { count: 1, short: 1, at: 0, passed: false } : "none"]);
    });

    it("A CALL THAT A PAGE MAKES BY ITSELF IS A MOMENT LIKE A PRESS (the host cannot tell them apart): the figure less one are handed on, the page calls its plugin with nobody pressing, and the count is at nought: the figure go on after it, every one asked of the node, and the next is held", async () => {
        const h = made();
        const view = await h.page();
        widens(h, 1);
        await h.up();
        widened(h, 2, MOST_UNATTENDED - 2);
        // (As a page's own script calls: nothing that reaches the host says whether a person pressed.)
        h.host.call(view.channel, 9, "refresh", "{}");
        const after = handed(h);
        const more = widened(h, MOST_UNATTENDED, MOST_UNATTENDED + 1);
        expect([after, h.asked().length, held(h)]).toEqual([0, 2 * MOST_UNATTENDED - 1, [more[MOST_UNATTENDED]]]);
    });

    it.each([
        ["a day passes on the host's clock, and every timer due by then runs", (h: Made) => h.pass(DAY)],
        ["the node tells of a head", (h: Made) => h.head(11)],
        ["the node answers the one that is followed", (h: Made) => h.answers(MOST_UNATTENDED - 1, 10, "so far")],
        // (As the host does where the app's plugin is started anew: what it held for the instance is dropped.)
        ["the plugin's instance ends", (h: Made) => (h.host as unknown as { instanceOver(app: string): void }).instanceOver(APP)],
    ] as const)("NOTHING BUT A MOMENT SETS THE COUNT TO NOUGHT: the figure less one are handed on, then %s: one more is handed on, the next is held, and the page is told why", async (_what, between) => {
        const h = made();
        const view = await h.page();
        widens(h, 1);
        await h.up();
        widened(h, 2, MOST_UNATTENDED - 2);
        await between(h);
        const more = widened(h, MOST_UNATTENDED, 2);
        expect([h.asked().length, held(h), view.states().at(-1)]).toEqual([MOST_UNATTENDED, [more[1]], ON_HOLD]);
    });

    it("WHAT A MOMENT PASSES ON COUNTS ONE, FROM NOUGHT: an app is held at the figure; a moment inside the wait passes nothing on; one after it has the held one asked of the node, and that is the first of the next count: the figure less one go on after it, and the next is held (count 2, the doubled wait from there)", async () => {
        const h = made();
        const view = await h.page();
        const first = widens(h, 1);
        await h.up();
        const at = h.clock();
        const calls = [first, ...widened(h, 2, MOST_UNATTENDED)];
        const atTheFigure = [h.asked().length, held(h)];
        await h.pass(1999);
        h.host.pageFront(view.channel);
        const inside = [h.asked().length, held(h)];
        await h.pass(1);
        h.host.pageFront(view.channel);
        const after = [h.asked().length, held(h), record(h, at)];
        const more = widened(h, MOST_UNATTENDED + 2, MOST_UNATTENDED);
        expect({ atTheFigure, inside, after, then: [h.asked().length, held(h), record(h, at)] }).toEqual({
            atTheFigure: [MOST_UNATTENDED, [calls[MOST_UNATTENDED]]],
            inside: [MOST_UNATTENDED, [calls[MOST_UNATTENDED]]],
            after: [MOST_UNATTENDED + 1, [], { count: 1, short: 0, at: 0, passed: true }],
            then: [2 * MOST_UNATTENDED, [more[MOST_UNATTENDED - 1]], { count: 2, short: 0, at: 2000, passed: false }],
        });
    });

    it("MORE CALLS ARE HELD THAN THE FIGURE (after a refusal the plugin went on subscribing: two more than the figure), and a moment comes after the wait: THE PASSING ON IS UNDER THE FIGURE TOO. `MOST_UNATTENDED` are handed on, in the order they were made; the last two are held again, under a record made at the figure (count 2), and a page of the app that connects then is told that reason", async () => {
        const h = made();
        const view = await h.page();
        h.call("subscribe", LIST);
        await h.up();
        h.said({ type: "result", sub: 1, block: 10, status: 403, body: new TextEncoder().encode("permission denied") });
        const at = h.clock();
        const waiting = widened(h, 2, MOST_UNATTENDED + 2);
        const before = [h.asked().length, held(h).length];
        await h.pass(2000);
        h.host.pageFront(view.channel);
        const late = await h.page();
        expect([before, h.asked(), followed(h), held(h), record(h, at), late.states().at(-1)]).toEqual([
            [1, MOST_UNATTENDED + 2],
            Array.from({ length: 1 + MOST_UNATTENDED }, (_, n) => n + 1),
            [1 + MOST_UNATTENDED],
            waiting.slice(-2),
            { count: 2, short: 0, at: 2000, passed: false },
            ON_HOLD,
        ]);
    });

    it("ONE THAT IS HELD COUNTS NOTHING: after one that was answered and let go of at once the same query is held; the plugin asks it and lets go of it more often than the figure, then opens its subscription anew with other queries, the figure less one: every one of those is asked of the node, and nothing is held", async () => {
        const h = made();
        await h.page();
        const first = h.call("subscribe", LIST);
        await h.up();
        h.answers(1, 10, "the list");
        h.dropped(first);
        for (let n = 0; n < MOST_UNATTENDED + 8; ++n) h.dropped(h.call("subscribe", LIST));
        const same = h.asked().length;
        widened(h, 2, MOST_UNATTENDED - 1);
        expect([same, h.asked().length, held(h)]).toEqual([1, MOST_UNATTENDED, []]);
    });

    it("A SUBSCRIPTION TO THE HEAD COUNTS NOTHING (the node is asked nothing for it): more of them than the figure, then the plugin's one subscription opened anew as often as the figure: every one of those is asked of the node, and nothing is held", async () => {
        const h = made();
        await h.page();
        for (let n = 0; n < MOST_UNATTENDED + 8; ++n) h.call("subscribe", { request: { content_type: "application/x-psibase-head", body: "" } });
        widens(h, 1);
        await h.up();
        widened(h, 2, MOST_UNATTENDED - 1);
        expect([h.asked().length, held(h)]).toEqual([MOST_UNATTENDED, []]);
    });

    it("CONNECTIONS THAT OPEN, ARE SENT THE SUBSCRIBE AND ARE LOST COUNT: a page left alone, whose plugin subscribes again each time its subscription ends with the connection. Each one is handed on and asked of the node on the next connection, up to the figure; at the next lost connection its subscribe is held, the connection that follows is asked nothing, and the page is told why", async () => {
        const h = made();
        const view = await h.page();
        const calls = [h.call("subscribe", LIST)];
        // (EIGHT LOST CONNECTIONS MORE THAN THE FIGURE ARE ALLOWED: a host that holds nothing ends there, red, and not never.)
        h.plugin.heard = (reply) => {
            if (reply.method === "error" && calls.length < MOST_UNATTENDED + 8) calls.push(h.call("subscribe", LIST));
        };
        await h.up();
        const at = h.clock();
        for (let lost = 1; lost <= MOST_UNATTENDED + 8 && held(h).length === 0; ++lost) {
            h.sockets.at(-1)!.onclose!({ code: 1006, reason: "gone" });
            // (The longest pause before the socket connects again.)
            await h.pass(10_000);
            await h.up();
        }
        expect([h.asked().length, held(h), record(h, at), h.sockets.length, h.sockets.at(-1)!.sent.filter((m) => m.query).length, view.states().at(-1)]).toEqual([
            MOST_UNATTENDED,
            [calls[MOST_UNATTENDED]],
            { count: 1, short: 0, at: (MOST_UNATTENDED - 1) * 10_000, passed: false },
            MOST_UNATTENDED + 1,
            0,
            ON_HOLD,
        ]);
    }, 60_000);

    it("A NODE THAT CANNOT BE REACHED HOLDS NOBODY: an hour of attempts at a connection, none of which opens, and a plugin that subscribes again each time its subscription ends with one. Each of those is taken off the count when its attempt ends: nothing is held and no record is made. When a connection opens, the one that is listed is asked of the node, followed and answered, and the page was told no \"not live\" in all that time", async () => {
        const h = made();
        const view = await h.page();
        const calls = [h.call("subscribe", LIST)];
        h.plugin.heard = (reply) => {
            if (reply.method === "error") calls.push(h.call("subscribe", LIST));
        };
        const at = h.clock();
        // (Each attempt ends before it opens, and the socket makes the next after its pause, 10 s at the longest.)
        while (h.clock() - at < HOUR) {
            h.sockets.at(-1)!.onclose!(GONE);
            await h.pass(10_000);
        }
        const unreached = [calls.length, h.asked(), held(h), record(h, at)];
        await h.up();
        h.answers(calls.length, 10, "the list");
        expect([unreached, h.asked(), followed(h), answersOf(h, calls.at(-1)!), view.states().filter((state) => state.startsWith("not live"))]).toEqual([
            [1 + HOUR / 10_000, [], [], "none"],
            [calls.length],
            [calls.length],
            ["the list"],
            [],
        ]);
    }, 60_000);

    it("IN THE PAUSE AFTER AN ATTEMPT THAT FAILED, WITH NO CONNECTION OPEN OR BEING MADE, TWO SUBSCRIPTIONS OF ONE APP, EACH ASKED AGAIN AT ONCE WHEN ITS PLUGIN HEARS THAT IT WAS REPLACED, END AT THE FIGURE: none of them reaches the node, and a replacement takes nothing off the count. With `MOST_UNATTENDED` handed on the next is held; when a connection opens, the one that is listed last is asked, and the page is told why", async () => {
        const h = made();
        const view = await h.page();
        // (An attempt that ends before it opens: the first subscription ends with it, and the socket waits out its pause.)
        h.call("subscribe", LIST);
        h.sockets[0].onclose!(GONE);
        // (EIGHT MORE THAN THE FIGURE ARE ALLOWED: a host that holds nothing ends there, red, and not never.)
        const calls: number[] = [];
        const next = () => {
            const mine = calls.push(0) - 1;
            calls[mine] = h.call("subscribe", mine % 2 ? WIDER : LIST);
        };
        h.plugin.heard = (reply) => {
            if (reply.method === "error" && reply.value === REPLACED && calls.length < MOST_UNATTENDED + 8) next();
        };
        const at = h.clock();
        next();
        next();
        const inThePause = [h.sockets.length, h.asked(), calls.length, held(h), followed(h), record(h, at)];
        await h.pass(10_000);
        await h.up();
        // (The first call was subscription 1, so the last of the figure that were handed on is one more than the figure.)
        expect([inThePause, h.asked(), view.states().at(-1)]).toEqual([
            [1, [], MOST_UNATTENDED + 1, [calls[MOST_UNATTENDED]], [MOST_UNATTENDED + 1], { count: 1, short: 0, at: 0, passed: false }],
            [MOST_UNATTENDED + 1],
            ON_HOLD,
        ]);
    });

    it("A MOMENT BETWEEN A HANDING AND THE FAILED ATTEMPT THAT ENDS IT: THE COUNT DOES NOT GO BELOW NOUGHT. The moment set the count to nought, so the one that ends unsent has nothing in it to take off: when a connection opens, the figure are handed on, and the next is held", async () => {
        const h = made();
        const view = await h.page();
        widens(h, 1);
        h.host.pageFront(view.channel);
        h.sockets[0].onclose!(GONE);
        const after = handed(h);
        await h.pass(10_000);
        await h.up();
        const more = widened(h, 2, MOST_UNATTENDED + 1);
        expect([after, h.asked().length, held(h)]).toEqual([0, MOST_UNATTENDED, [more[MOST_UNATTENDED]]]);
    });

    it("A MOMENT, THEN A SECOND SUBSCRIPTION, WHICH TAKES THE FIRST ONE'S PLACE WHILE NO CONNECTION IS OPEN: THE SECOND KEEPS ITS ONE. The first, never sent, ends by the replacement, which takes nothing off: the count is the second one's, and when the connection opens the figure less one go on after it and the next is held", async () => {
        const h = made();
        const view = await h.page();
        widens(h, 1);
        h.host.pageFront(view.channel);
        widens(h, 2);
        const after = handed(h);
        await h.up();
        const more = widened(h, 3, MOST_UNATTENDED);
        expect([after, h.asked().length, held(h)]).toEqual([1, MOST_UNATTENDED, [more[MOST_UNATTENDED - 1]]]);
    });

    it("WHAT IS TAKEN OFF IS OFF BEFORE THE PLUGIN HEARS OF THE END: an app one short of the figure loses its connection, and its plugin subscribes again each time its subscription ends. That one brings the count to the figure and is only listed: each attempt that fails takes it off, and the one the plugin asks on hearing of it is handed on, not held, attempt after attempt. A connection that opens is sent it; when that one is lost, the count stands at the figure, the plugin's next is held, and the page is told why", async () => {
        const h = made();
        const view = await h.page();
        widens(h, 1);
        await h.up();
        widened(h, 2, MOST_UNATTENDED - 2);
        const at = h.clock();
        // (The plugin asks again at each end from here on: sixteen at most, where ten are expected.)
        const again: number[] = [];
        h.plugin.heard = (reply) => {
            if (reply.method === "error" && again.length < 16) again.push(h.call("subscribe", LIST));
        };
        h.sockets.at(-1)!.onclose!(GONE);
        for (let attempt = 0; attempt < 8; ++attempt) {
            await h.pass(10_000);
            h.sockets.at(-1)!.onclose!(GONE);
        }
        const unreached = [again.length, h.asked().length, held(h), record(h, at), handed(h)];
        await h.pass(10_000);
        await h.up();
        const reached = [h.asked().length, held(h)];
        h.sockets.at(-1)!.onclose!(GONE);
        await h.pass(10_000);
        await h.up();
        expect([unreached, reached, held(h), view.states().at(-1)]).toEqual([
            [9, MOST_UNATTENDED - 1, [], "none", MOST_UNATTENDED],
            [MOST_UNATTENDED, []],
            [again[9]],
            ON_HOLD,
        ]);
    });

    it("TWO ATTEMPTS AT A CONNECTION FAIL IN ONE TURN (the node had no place, the sign-in is renewed on a connection that had asked, and no connection can be made), and the plugin asks another query each time it hears that its subscription ended. Each of the two that end unsent is taken off before its plugin hears of it: the count the plugin's next one meets is nought each time, and it ends at one, the one that is listed, which is asked when a connection opens", async () => {
        const h = made();
        await h.page();
        const calls = [h.call("subscribe", LIST)];
        /** The count at each end the plugin hears of, before it asks again. */
        const met: number[] = [];
        h.plugin.heard = (reply) => {
            if (reply.method !== "error" || calls.length >= 8) return;
            met.push(handed(h));
            // (The same query once, which a node that has no place is not asked again for; then another each time.)
            calls.push(h.call("subscribe", calls.length === 1 ? LIST : ask(`{ markets again${calls.length} }`)));
        };
        await turns();
        h.sockets[0].onopen!({});
        h.sockets[0].onclose!({ code: 1013, reason: "full" });
        // A page connects: a moment, at which the node is asked again, and that connection opens.
        await h.page();
        h.sockets[1].onopen!({});
        h.network.down = true;
        h.host.renewed();
        const inThatTurn = [met, handed(h), followed(h), held(h), record(h, 0), answersOf(h, calls[2]), answersOf(h, calls[3])];
        h.network.down = false;
        await h.pass(10_000);
        await h.up();
        expect([inThatTurn, h.asked()]).toEqual([[[1, 0, 0, 0], 1, [5], [], "none", ["lost: no network"], ["lost: no network"]], [1, 2, 5]]);
    });

    it("A PLUGIN THAT TRAPS ON HEARING THAT ITS SUBSCRIPTION ENDED DOES NOT KEEP THE APP AFTER IT FROM BEING TOLD: two apps have one subscribe each listed while the connection is being made, the attempt fails, and the first app's plugin traps on hearing of it. The second app's call is failed too, and its one is taken off its count as the first one's is; the page is told that the connection is lost, the throw comes up, and the socket makes its next attempt", async () => {
        const h = made();
        const view = await h.page();
        const first = h.call("subscribe", LIST);
        const second = h.call("subscribe", LIST, OTHER);
        h.plugin.heard = (reply) => {
            if (reply.id === first && reply.method === "error") throw new Error("the plugin's module trapped");
        };
        const listed = [handed(h), handed(h, OTHER)];
        expect(() => h.sockets[0].onclose!(GONE)).toThrow("the plugin's module trapped");
        const told = [handed(h), handed(h, OTHER), followed(h), answersOf(h, second), view.states().at(-1)];
        await h.pass(10_000);
        expect([listed, told, h.sockets.length]).toEqual([[1, 1], [0, 0, [], [LOST], `stale: ${LOST}`], 2]);
    });

    it.each([
        ["IT HAS NO CHANNEL OF ITS OWN IN THIS HOST, and no moment comes: its handings add up, and after one more the next is held", false, false],
        ["IT HAS NO CHANNEL OF ITS OWN IN THIS HOST, and a moment of the other app's page comes: that is a moment for it too. Its count is at nought: the figure less one go on, and nothing is held", false, true],
        ["it has a page of its own, and a moment of the other app's page comes: that is no moment of its own. Its count stands: after one more the next is held", true, true],
    ] as const)("AN APP WHOSE PLUGIN RUNS BESIDE ANOTHER APP'S PAGE has the figure less one handed on. %s", async (_what, own, moment) => {
        const h = made();
        const view = await h.page();
        if (own) await h.page(OTHER);
        widens(h, 1, OTHER);
        await h.up();
        const at = h.clock();
        widened(h, 2, MOST_UNATTENDED - 2, OTHER);
        if (moment) h.host.pageFront(view.channel);
        const more = widened(h, MOST_UNATTENDED, MOST_UNATTENDED - 1, OTHER);
        expect([h.asked().length, held(h), record(h, at, OTHER)]).toEqual(
            moment && !own ? [2 * (MOST_UNATTENDED - 1), [], "none"] : [MOST_UNATTENDED, more.slice(1), { count: 1, short: 0, at: 0, passed: false }],
        );
    });
});
