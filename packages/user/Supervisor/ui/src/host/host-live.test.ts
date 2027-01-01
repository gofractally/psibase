// @vitest-environment node
// A PAGE'S LIVE QUERY in the host (host.ts `live`, `liveStop`, `process`, `detach`): opened on the page's own app's
// plugin, answered more than once in BYTES, stopped at the plugin by the page's word and when the page goes.
// The broker here is a stand-in that records what it is asked (the real one: live-wasm.test.ts and
// rust/psibase_broker/tests/live.rs).
import { describe, expect, it } from "vitest";

import type { Outcome, Outside } from "./broker";
import { type Channel, ClientHost, type HostDeps, MAX_LIVE_PER_PAGE, type Payload } from "./host";
import { channelOf } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 0));
const none = (more: Partial<Outcome> = {}): Outcome => ({ error: null, request: 0, hostCalls: [], outside: [], log: [], nextDeadline: 0, ...more });
/** Bytes that are no text: what a hop that made text of them would not give back. */
const BYTES = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28, 0xfe]);

const made = () => {
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        session: 7,
        now: () => 1000,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const asked: { live: { app: string; query: Uint8Array; request: number }[]; cancelled: { app: string; request: number }[]; calls: string[] } = { live: [], cancelled: [], calls: [] };
    /** What the stand-in answers the next `live` with, in place of opening it. */
    let refuse: string | undefined;
    let last = 40;
    const live = (app: string, query: Uint8Array) => {
        if (refuse !== undefined) return none({ error: refuse });
        const request = ++last;
        asked.live.push({ app, query, request });
        return none({ request });
    };
    const broker = {
        live,
        // (On a channel that shows one stored action a live query is opened under its ticket.)
        liveTicket: live,
        cancel: (app: string, request: number) => (asked.cancelled.push({ app, request }), none()),
        call: (app: string, method: string) => (asked.calls.push(`${app}.${method}`), none({ request: ++last })),
        listen: () => undefined,
    };
    const inner = host as unknown as { broker: unknown; plugins: Map<string, Promise<boolean>>; channels: Set<Channel>; shows: Set<Channel>; process(outcome: Outcome): void; open: Map<number, unknown> };
    inner.broker = broker;
    /** A page of `app`, attached, whose app's plugin is started (of `there`: whether it has one). With `ticket`: a channel that shows one stored action of `app`, attached, in the page's place. */
    const page = (app: string, there: boolean | Promise<boolean> = true, ticket?: bigint) => {
        const got: Payload[] = [];
        const channel: Channel = channelOf({ app, send: (payload) => void got.push(payload), ...(ticket === undefined ? {} : { ticket, session: 7 }) });
        inner.plugins.set(app, Promise.resolve(there));
        (ticket === undefined ? inner.channels : inner.shows).add(channel);
        return { channel, got };
    };
    /** The broker says: an answer of the live query `request`, or its end. */
    const says = (request: number, app: string, what: { block: number; pending?: boolean; followed?: boolean; answer: Uint8Array } | { ok: true } | { error: string }) => {
        const message: Outside =
            "answer" in what
                ? { to: `${app}/view`, from: app, inReplyTo: request, method: "next", json: "null", live: { block: what.block, pending: what.pending ?? false, followed: what.followed ?? true, answer: what.answer } }
                : "ok" in what
                  ? { to: `${app}/view`, from: app, inReplyTo: request, method: "ok", json: "null", live: null }
                  : { to: `${app}/view`, from: app, inReplyTo: request, method: "error", json: JSON.stringify(what.error), live: null };
        inner.process(none({ outside: [message] }));
    };
    return { host, inner, page, says, asked, refuseNext: (why: string | undefined) => (refuse = why) };
};

describe("a page's live query (host.ts `live`)", () => {
    it("is opened on the page's own app's plugin with the query's bytes as they are; each answer goes to the page in bytes; stopped, the plugin is told and nothing more is delivered", async () => {
        const h = made();
        const board = h.page("board");
        h.host.live(board.channel, 3, BYTES);
        await turns();
        expect(h.asked.live).toHaveLength(1);
        const { app, query, request } = h.asked.live[0];
        expect(app).toBe("board");
        expect(query).toBeInstanceOf(Uint8Array);
        expect([...query]).toEqual([...BYTES]);
        // The first answer, and the next after a change: the request stays open between them.
        const first = new Uint8Array([1, 0xff, 0, 0x80]);
        h.says(request, "board", { block: 5, answer: first });
        h.says(request, "board", { block: 6, pending: true, followed: false, answer: new Uint8Array([2, 0xfe]) });
        expect(board.got).toHaveLength(2);
        const item = board.got[0] as Extract<Payload, { kind: "live" }>;
        expect(item).toEqual({ kind: "live", id: 3, block: 5, pending: false, followed: true, answer: first });
        expect(item.answer).toBeInstanceOf(Uint8Array);
        expect(board.got[1]).toEqual({ kind: "live", id: 3, block: 6, pending: true, followed: false, answer: new Uint8Array([2, 0xfe]) });
        // The page stops it.
        h.host.liveStop(board.channel, 3);
        expect(h.asked.cancelled).toEqual([{ app: "board", request }]);
        // What the plugin had sent before it heard is nobody's.
        h.says(request, "board", { block: 7, answer: new Uint8Array([3]) });
        expect(board.got).toHaveLength(2);
        // Stopped twice, or what was never opened: nothing.
        h.host.liveStop(board.channel, 3);
        h.host.liveStop(board.channel, 99);
        expect(h.asked.cancelled).toHaveLength(1);
    });

    it("of a page that goes away is stopped at the plugin: each of its queries, and no other page's", async () => {
        const h = made();
        const board = h.page("board");
        const other = h.page("board");
        h.host.live(board.channel, 1, BYTES);
        h.host.live(board.channel, 2, BYTES);
        h.host.live(other.channel, 1, BYTES);
        await turns();
        const [a, b, c] = h.asked.live.map((l) => l.request);
        h.host.detach(board.channel);
        expect(h.asked.cancelled).toEqual([
            { app: "board", request: a },
            { app: "board", request: b },
        ]);
        // The page that stayed is still answered; the one that went is told nothing.
        h.says(c, "board", { block: 1, answer: new Uint8Array([9]) });
        h.says(a, "board", { block: 1, answer: new Uint8Array([9]) });
        expect(other.got).toHaveLength(1);
        expect(board.got).toEqual([]);
    });

    it("is refused in the broker's own words where the plugin is of contract 5, and nothing stays open", async () => {
        const h = made();
        const old = h.page("old");
        const words = "old's client plugin answers no live query: it is of contract 5, and only a module of contract 6 answers more than once";
        h.refuseNext(words);
        h.host.live(old.channel, 1, BYTES);
        await turns();
        expect(old.got).toEqual([{ kind: "live-end", id: 1, message: words }]);
        expect(h.inner.open.size).toBe(0);
        h.host.liveStop(old.channel, 1);
        h.host.detach(old.channel);
        expect(h.asked.cancelled).toEqual([]);
        // An app with no plugin: in words too, and the broker is not asked.
        const bare = h.page("bare", false);
        h.refuseNext(undefined);
        h.host.live(bare.channel, 1, BYTES);
        await turns();
        expect(bare.got).toEqual([{ kind: "live-end", id: 1, message: "bare has no client plugin" }]);
        expect(h.asked.live).toEqual([]);
    });

    it("reaches the plugin of the app the page's channel is of and no other: nothing the page says names one", async () => {
        const h = made();
        const shop = h.page("shop");
        h.page("board");
        // (The host's `live` takes a channel, a number, bytes, and the frame's word that the query only reads
        // (frame.ts `onlyReads`): there is nowhere to name an app.)
        expect(h.host.live.length).toBe(4);
        h.host.live(shop.channel, 1, BYTES);
        await turns();
        expect(h.asked.live.map((l) => l.app)).toEqual(["shop"]);
        // And a page stops only its own: the same number on another page's channel is another query.
        const board = [...h.inner.channels].find((c) => c.app === "board")!;
        h.host.liveStop(board, 1);
        expect(h.asked.cancelled).toEqual([]);
    });

    it(`is refused in words past ${MAX_LIVE_PER_PAGE} open on one page, and taken again once one is stopped; another page has its own count`, async () => {
        const h = made();
        const board = h.page("board");
        const other = h.page("board");
        for (let id = 1; id <= MAX_LIVE_PER_PAGE; ++id) h.host.live(board.channel, id, BYTES);
        h.host.live(board.channel, 1000, BYTES);
        await turns();
        expect(MAX_LIVE_PER_PAGE).toBe(64);
        expect(h.asked.live).toHaveLength(MAX_LIVE_PER_PAGE);
        expect(board.got).toEqual([{ kind: "live-end", id: 1000, message: "too many live queries are open on this page (64): stop one first" }]);
        h.host.live(other.channel, 1, BYTES);
        h.host.liveStop(board.channel, 5);
        h.host.live(board.channel, 1001, BYTES);
        await turns();
        expect(h.asked.live).toHaveLength(MAX_LIVE_PER_PAGE + 2);
        expect(board.got).toHaveLength(1);
        // A number of the page's that is open is not opened again.
        h.host.live(board.channel, 6, BYTES);
        await turns();
        expect(h.asked.live).toHaveLength(MAX_LIVE_PER_PAGE + 2);
    });

    it("ends once, with the words where there are some (an answer over the size a stream carries), and without where the plugin ended it; nothing is stopped after", async () => {
        const h = made();
        const board = h.page("board");
        h.host.live(board.channel, 1, BYTES);
        h.host.live(board.channel, 2, BYTES);
        await turns();
        const [a, b] = h.asked.live.map((l) => l.request);
        const words = "an item of 8388609 bytes is more than a stream carries (8388608 bytes)";
        h.says(a, "board", { error: words });
        h.says(b, "board", { ok: true });
        expect(board.got).toEqual([
            { kind: "live-end", id: 1, message: words },
            { kind: "live-end", id: 2 },
        ]);
        h.says(a, "board", { block: 1, answer: new Uint8Array([1]) });
        expect(board.got).toHaveLength(2);
        h.host.liveStop(board.channel, 1);
        h.host.detach(board.channel);
        expect(h.asked.cancelled).toEqual([]);
        // (An ended one no longer counts as open.)
        expect(h.inner.open.size).toBe(0);
    });

    it("stopped before its plugin was started is never asked of the broker", async () => {
        const h = made();
        let start!: (there: boolean) => void;
        const board = h.page("board", new Promise<boolean>((r) => (start = r)));
        h.host.live(board.channel, 1, BYTES);
        h.host.live(board.channel, 2, BYTES);
        h.host.liveStop(board.channel, 1);
        start(true);
        await turns();
        expect(h.asked.live).toHaveLength(1);
        expect(h.asked.cancelled).toEqual([]);
        expect(board.got).toEqual([]);
    });

    it("is told ended when the host is over", async () => {
        const h = made();
        const board = h.page("board");
        h.host.live(board.channel, 4, BYTES);
        await turns();
        h.host.end();
        expect(board.got).toEqual([{ kind: "live-end", id: 4, message: "the session ended" }]);
    });

    it("WHOSE PLUGIN IS STILL BEING STARTED WHEN THE HOST IS OVER is told ended then, once (one the page had stopped is not); when the start comes back nothing more is said of it and the broker is asked nothing; a channel that shows one stored action is told as a page is", async () => {
        for (const ticket of [undefined, 9n]) {
            const h = made();
            let start!: (there: boolean) => void;
            const board = h.page("board", new Promise<boolean>((r) => (start = r)), ticket);
            h.host.live(board.channel, 1, BYTES);
            h.host.live(board.channel, 2, BYTES);
            h.host.liveStop(board.channel, 1);
            h.host.end();
            expect(board.got, `ticket ${ticket}`).toEqual([{ kind: "live-end", id: 2, message: "the session ended" }]);
            start(true);
            await turns();
            expect([board.got.length, h.asked.live], `ticket ${ticket}`).toEqual([1, []]);
        }
    });
});

describe("a call a plugin answers more than once (host.ts `process`)", () => {
    it("is answered once, as refused, and the plugin is told that nobody waits; a call answered once is as before", async () => {
        const h = made();
        const board = h.page("board");
        h.host.call(board.channel, 11, "live", "{}");
        h.host.call(board.channel, 12, "read", "{}");
        await turns();
        const [first, second] = [...h.inner.open.keys()];
        h.inner.process(none({ outside: [{ to: "board/view", from: "board", inReplyTo: first, method: "next", json: "{}" }] }));
        expect(board.got).toEqual([{ kind: "reply", id: 11, ok: false, source: "host", message: "board's plugin answers this more than once: a page opens it as a live query" }]);
        expect(h.asked.cancelled).toEqual([{ app: "board", request: first }]);
        h.inner.process(none({ outside: [{ to: "board/view", from: "board", inReplyTo: first, method: "next", json: "{}" }] }));
        expect(board.got).toHaveLength(1);
        h.inner.process(none({ outside: [{ to: "board/view", from: "board", inReplyTo: second, method: "ok", json: "5" }] }));
        expect(board.got[1]).toEqual({ kind: "reply", id: 12, ok: true, json: "5" });
        expect(h.asked.cancelled).toHaveLength(1);
    });
});

describe("a page's call that still waits for its plugin when the host is over (host.ts `call`)", () => {
    it("is answered once that the session ended, when the start comes back, and the broker is asked nothing: a host that is over enters no call", async () => {
        const h = made();
        let start!: (there: boolean) => void;
        const board = h.page("board", new Promise<boolean>((r) => (start = r)));
        h.host.call(board.channel, 3, "read", "{}");
        h.host.end();
        await turns();
        // (Not at the host's end: nothing is sent before the start is back.)
        expect(board.got).toEqual([]);
        start(true);
        await turns();
        expect([board.got, h.asked.calls]).toEqual([[{ kind: "reply", id: 3, ok: false, source: "host", code: "session-ended", message: "the session ended" }], []]);
    });
});
