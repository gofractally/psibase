// STOPGAP for gofractally/psibase#2311 phase 4: goes with own-events.ts.
import { buildOwnEventsRequest } from "@psibase/common-lib/messaging";
import { afterEach, describe, expect, it, vi } from "vitest";

import {
    ownEventsCodec,
    ownEventsTokenIs,
    registerOwnEvents,
} from "./own-events";
import { accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { type CallHandler } from "./window-messaging";

const MINE = accountNumber("myapp");
const OTHER = accountNumber("other");

const fromHex = (hex: string) =>
    Uint8Array.from(hex.match(/../g) ?? [], (byte) => parseInt(byte, 16));
const toHex = (bytes: Uint8Array) =>
    Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");

// What the Python client (programs/psinode/tests/test_ui_events.py) and
// Python psio pack for the same values: its `Request` records, and the
// messages of psibase/UiEvent.hpp declared the same way, with
// `account_to_number("myapp")` and `("other")` as the services.
const PYTHON = {
    // Request(token='tok'), Request(token='')
    token: "040000000400000001746f6b",
    signOut: "040000000400000001",
    // Request(query=Query(1, myapp, body='{ mine }')): target '/graphql'
    query:
        "10000000100000001100000012000000130000000000001c000000" +
        "0100000000000000a814a5481c000000240000002500000026000000" +
        "2f6772617068716c0000017b206d696e65207d",
    // Request(unsubscribe=[myapp])
    unsubscribe: "080000000800000009000000000100000000a814a548",
    // UiEventBody(myapp, 1 << 56 | 2, b'\x01\x02\x03'),
    // UiEventBody(other, 1 << 56 | 1, b'\x04'), UiEventBody(myapp, 2 << 56 | 1, b'')
    bodies: [
        "120000000000a814a54802000000000000011200010203",
        "12000000000020d98d0e0100000000000001120004",
        "120000000000a814a54801000000000000021200",
    ],
    // EventsSubscribed(7)
    subscribed: "000407000000",
    // EventsOfBlock(300, 17, [the three bodies], 1766102400),
    // EventsOfBlock(300, 17, [], 1766102400): the last member is the
    // block's time (gofractally/psibase#2659)
    events:
        "01100000002c0100001100000010000000809544690c0000002300000038000000" +
        "120000000000a814a54802000000000000011200010203" +
        "12000000000020d98d0e0100000000000001120004" +
        "120000000000a814a54801000000000000021200",
    noEvents: "01100000002c010000110000001000000080954469",
    // What the node sent before the time was a member, which is not read:
    // the two messages above as Python packs the record without it
    eventsBefore2659:
        "010c0000002c010000110000000c0000000c0000002300000038000000" +
        "120000000000a814a54802000000000000011200010203" +
        "12000000000020d98d0e0100000000000001120004" +
        "120000000000a814a54801000000000000021200",
    noEventsBefore2659: "010c0000002c010000110000000c000000",
    // EventsReset(9)
    reset: "020409000000",
    // QueryResult(17, 300, 200, '{"data":"é"}'), QueryResult(1, 2, 404, b'')
    result:
        "030e000000110000002c010000c8000e0000007b2264617461223a22c3a9227d",
    noResult: "030e000000010000000200000094010e000000",
    // EventsGap(17, 250)
    gap: "040811000000fa000000",
};

// The same messages laid out here, for the numbers the relay test needs.
// Each layout is held against Python's bytes below. Every record starts
// with the size of its fixed part (it can gain members); what says where
// something is counts from the end of that size.
const u16 = (n: number) => [n & 255, (n >> 8) & 255];
const u32 = (n: number) => [n & 255, (n >> 8) & 255, (n >> 16) & 255, n >>> 24];
const u64 = (n: bigint) =>
    Array.from({ length: 8 }, (_, i) => Number((n >> BigInt(8 * i)) & 255n));
const message = (...parts: number[][]) => new Uint8Array(parts.flat()).buffer;
/** A packed UiEventBody: [18], service, type, where the data is, the data. */
const body = (service: bigint, type: bigint, ...data: number[]) => [
    ...u16(18),
    ...u64(service),
    ...u64(type),
    ...u16(18),
    ...data,
];
/** The time every message of events here says its block has. */
const TIME = 1766102400;
/** [1][16][block][sub][where the list is][time][where each body is]*n [body]*n */
const events = (block: number, sub: number, ...bodies: number[][]) => {
    let at = 4 * bodies.length;
    const starts = bodies.map((b) => u32((at += b.length) - b.length));
    return message(
        [1],
        u32(16),
        u32(block),
        u32(sub),
        u32(16),
        u32(TIME),
        ...starts,
        ...bodies,
    );
};
/** [3][14][sub][block][status][where the body is][body] */
const result = (sub: number, block: number, status: number, text: string) =>
    message([3], u32(14), u32(sub), u32(block), u16(status), u32(14), [
        ...new TextEncoder().encode(text),
    ]);
const subscribed = (block: number) => message([0], [4], u32(block));
const reset = (block: number) => message([2], [4], u32(block));
const gap = (sub: number, oldest: number) =>
    message([4], [8], u32(sub), u32(oldest));

const UI = 1n << 56n;
const mine = body(MINE, UI | 2n, 1, 2, 3);
const other = body(OTHER, UI | 1n, 4);
const empty = body(MINE, (2n << 56n) | 1n);

describe("the packed messages", () => {
    it("lays the test's messages out as Python packs them", () => {
        const same = (built: ArrayBuffer, hex: string) =>
            expect(toHex(new Uint8Array(built))).toBe(hex);
        expect([mine, other, empty].map((b) => toHex(new Uint8Array(b)))).toEqual(
            PYTHON.bodies,
        );
        same(subscribed(7), PYTHON.subscribed);
        same(events(300, 17, mine, other, empty), PYTHON.events);
        same(events(300, 17), PYTHON.noEvents);
        same(reset(9), PYTHON.reset);
        same(result(17, 300, 200, '{"data":"é"}'), PYTHON.result);
        same(result(1, 2, 404, ""), PYTHON.noResult);
        same(gap(17, 250), PYTHON.gap);
    });

    it("packs requests as the Python client does", async () => {
        const { request } = await ownEventsCodec();
        expect(toHex(request({ token: "tok" }))).toBe(PYTHON.token);
        expect(toHex(request({ token: "" }))).toBe(PYTHON.signOut);
        expect(
            toHex(request({ query: { sub: 1, service: MINE, body: "{ mine }" } })),
        ).toBe(PYTHON.query);
        expect(toHex(request({ unsubscribe: [MINE] }))).toBe(PYTHON.unsubscribe);
    });

    it("reads each message Python packs", async () => {
        const { read } = await ownEventsCodec();
        const from = (hex: string) => read(fromHex(hex).buffer, MINE);
        // `subscribed` answers a plain subscribe, never sent here.
        expect(from(PYTHON.subscribed)).toEqual({});
        expect(from(PYTHON.reset)).toEqual({
            message: { kind: "reset", block: 9 },
        });
        expect(from(PYTHON.result)).toEqual({
            sub: 17,
            message: {
                kind: "result",
                block: 300,
                status: 200,
                body: '{"data":"é"}',
            },
        });
        // A refused or unknown query has a status and may have no body.
        expect(from(PYTHON.noResult)).toEqual({
            sub: 1,
            message: { kind: "result", block: 2, status: 404, body: "" },
        });
        expect(from(PYTHON.gap)).toEqual({
            sub: 17,
            message: { kind: "gap", block: 250 },
        });
        // The bodies of the app's own service, in order, and no others.
        expect(from(PYTHON.events)).toEqual({
            sub: 17,
            message: {
                kind: "events",
                block: 300,
                bodies: [fromHex(PYTHON.bodies[0]), fromHex(PYTHON.bodies[2])],
            },
        });
        expect(from(PYTHON.noEvents)).toEqual({
            sub: 17,
            message: { kind: "events", block: 300, bodies: [] },
        });
        // Bytes that are not a UiEventBody are nobody's.
        expect(read(events(1, 2, [1, 2, 3], mine), MINE).message).toEqual({
            kind: "events",
            block: 1,
            bodies: [new Uint8Array(mine)],
        });
    });

    it("refuses what is not a message", async () => {
        const { read } = await ownEventsCodec();
        const bad = (...parts: number[][]) =>
            expect(() => read(message(...parts), MINE)).toThrow();
        bad();
        bad([0]);
        bad([5], [8], u32(1), u32(1));
        // What the node sent before its records could grow: no size first
        bad([0], u32(1));
        bad([4], u32(1), u32(1));
        // A fixed part shorter than it says, and bytes after the record
        bad([0], [4], [1, 0, 0]);
        bad([0], [4], u32(1), [0]);
        bad([2], [4], u32(1), [0]);
        // A result without its status, or whose body is somewhere else; a
        // gap that is too long
        bad([3], u32(14), u32(1), u32(1), [0]);
        bad([3], u32(14), u32(1), u32(1), u16(200), u32(15), [0]);
        bad([4], [8], u32(1), u32(1), [0]);
        // Events: no list; a body that begins past the end; one that begins
        // before the one before it
        bad([1], u32(16), u32(1), u32(1));
        bad([1], u32(16), u32(1), u32(1), u32(16), u32(TIME), u32(40), mine);
        bad([1], u32(16), u32(1), u32(1), u32(16), u32(TIME), u32(8), u32(4), mine);
        // Events as the node sent them before the block's time was a
        // member (gofractally/psibase#2659): not read, with or without events
        expect(() => read(fromHex(PYTHON.eventsBefore2659).buffer, MINE)).toThrow();
        expect(() => read(fromHex(PYTHON.noEventsBefore2659).buffer, MINE)).toThrow();
        // Text is not spoken here: as bytes it is nothing.
        expect(() => read("{}" as unknown as ArrayBuffer, MINE)).toThrow();
    });
});

class FakeSocket {
    static all: FakeSocket[] = [];
    sent: string[] = [];
    closed = false;
    binaryType = "";
    onopen?: (() => void) | null;
    onmessage?: ((message: { data: ArrayBuffer }) => void) | null;
    onclose?: ((event?: { code: number }) => void) | null;
    onerror?: (() => void) | null;
    constructor(readonly url: string) {
        FakeSocket.all.push(this);
    }
    send(data: unknown) {
        // Only bytes are sent: a string would be a text frame.
        expect(data).toBeInstanceOf(Uint8Array);
        this.sent.push(toHex(data as Uint8Array));
    }
    close() {
        this.closed = true;
    }
}

describe("the relay", () => {
    it("keeps one socket: signs in first, queries the page's app only, holds events until the result, posts to the page's origin only, and asks again as whoever the user becomes", async () => {
        vi.stubGlobal("WebSocket", FakeSocket);
        const { request } = await ownEventsCodec();
        const PAGE = "https://myapp.psibase.localhost";
        const posted: { data: any; target: unknown }[] = [];
        vi.spyOn(window.parent, "postMessage").mockImplementation(((
            data: any,
            target: unknown,
        ) => void posted.push({ data, target })) as any);
        const handlers: CallHandler[] = [];
        const asked: string[] = [];
        let token: string | undefined = "tok";
        // How often the supervisor was told that the chain moved (it
        // forgets the query answers it remembers then).
        let moved = 0;
        // What the client host was told the page was sent (its floor rises to it: host/floor.ts).
        const saw: string[] = [];
        registerOwnEvents(
            handlers,
            async (origin) => {
                asked.push(origin);
                return { app: "myapp", origin, token };
            },
            () => moved++,
            (origin, block) => void saw.push(`${origin} ${block}`),
        );
        const ask = (id: string, query?: string) =>
            handlers[0].dispatch({
                // A page cannot choose the service or give a token: anything
                // else it sends along is not looked at.
                data: {
                    ...buildOwnEventsRequest(id, query),
                    service: "other",
                    token: "theirs",
                    sub: 99,
                },
                origin: PAGE,
            } as MessageEvent);
        const socketNo = (n: number) =>
            vi.waitFor(() => {
                expect(FakeSocket.all).toHaveLength(n);
                return FakeSocket.all[n - 1];
            });
        /** What the socket was sent from its `from`th message on. */
        const sent = (socket: FakeSocket, from: number, count: number) =>
            vi.waitFor(() => {
                expect(socket.sent).toHaveLength(from + count);
                return socket.sent.slice(from);
            });
        const payloads = (from: number) =>
            posted.slice(from).map((p) => p.data.payload);
        const query = (sub: number, body: string) =>
            toHex(request({ query: { sub, service: MINE, body } }));
        const say = (socket: FakeSocket, data: ArrayBuffer) =>
            socket.onmessage!({ data });

        ask("one", "{ mine }");
        const first = await socketNo(1);
        expect(asked).toEqual([PAGE]);
        expect(first.url).toMatch(/^wss?:\/\/x-events[.:].*\/subscribe$/);
        expect(first.binaryType).toBe("arraybuffer");
        expect(first.sent).toEqual([]);
        first.onopen!();
        // The token alone, then the query: to the page's app, at /graphql,
        // under the first number. Byte for byte what Python packs.
        expect(first.sent).toEqual([PYTHON.token, PYTHON.query]);
        const sub = 1;

        // Before the result: this subscription's events wait; another's,
        // and another's result and gap, are dropped for good.
        say(first, events(6, sub, other, mine));
        say(first, events(6, sub + 1, mine));
        say(first, result(sub + 1, 5, 200, "not mine"));
        say(first, gap(sub + 1, 3));
        say(first, subscribed(5));
        expect(posted).toEqual([]);

        say(first, result(sub, 5, 200, '{"data":1}'));
        // An answer is no news of a change; events are, each time they
        // are passed on, and the page will ask its service again for them.
        const before = moved;
        say(first, events(7, sub, mine, empty));
        expect(moved).toBe(before + 1);
        say(first, events(7, sub + 1, mine));
        expect(moved).toBe(before + 1); // another subscription's: not passed on
        expect(payloads(0)).toEqual([
            { kind: "result", block: 5, status: 200, body: '{"data":1}' },
            { kind: "events", block: 6, bodies: [new Uint8Array(mine)] },
            {
                kind: "events",
                block: 7,
                bodies: [new Uint8Array(mine), new Uint8Array(empty)],
            },
        ]);
        expect(posted.every((p) => p.data.id === "one")).toBe(true);
        expect(posted[0].data.type).toBe("OWN_EVENTS_MESSAGE");
        // The client host is told the block of this subscription's events and of its answer, for the page's
        // origin: not another subscription's, and not a block with no event of the page's service.
        expect(saw).toEqual([`${PAGE} 6`, `${PAGE} 5`, `${PAGE} 7`]);
        say(first, events(7, sub, other));
        expect(saw).toHaveLength(3);
        expect(payloads(3)).toEqual([{ kind: "events", block: 7, bodies: [] }]);
        posted.pop();
        moved -= 1;

        // A reset is the whole socket's; a gap is this subscription's.
        say(first, reset(8));
        say(first, gap(sub, 4));
        expect(moved).toBe(before + 3);
        expect(payloads(3)).toEqual([
            { kind: "reset", block: 8 },
            { kind: "gap", block: 4 },
        ]);

        // The same user: nothing happens.
        ownEventsTokenIs("tok");
        expect(first.sent).toHaveLength(2);
        // Signed out: the same socket is told it is nobody's now and asked
        // again under a new number; the page is told that what it holds is
        // to be read again, and then the new answer.
        ownEventsTokenIs(undefined);
        expect(first.closed).toBe(false);
        expect(first.sent.slice(2)).toEqual([
            PYTHON.signOut,
            query(sub + 1, "{ mine }"),
        ]);
        expect(payloads(5)).toEqual([{ kind: "reset", block: 7 }]);
        // What was still on its way as the user before is dropped.
        say(first, events(8, sub, mine));
        say(first, result(sub, 8, 200, "old"));
        say(first, events(9, sub + 1, mine));
        expect(payloads(6)).toEqual([]);
        say(first, result(sub + 1, 8, 200, "as nobody"));
        expect(payloads(6)).toEqual([
            { kind: "result", block: 8, status: 200, body: "as nobody" },
            { kind: "events", block: 9, bodies: [new Uint8Array(mine)] },
        ]);
        // Somebody else signs in: the same again, with their token.
        ownEventsTokenIs("tok2");
        expect(first.sent.slice(4)).toEqual([
            toHex(request({ token: "tok2" })),
            query(sub + 2, "{ mine }"),
        ]);
        expect(payloads(8)).toEqual([{ kind: "reset", block: 9 }]);
        expect(FakeSocket.all).toHaveLength(1);

        // A new request ends the one before it, on the same socket: its
        // user is the socket's already, so no token is sent again.
        token = "tok2";
        ask("two", "{ again }");
        expect(await sent(first, 6, 2)).toEqual([
            PYTHON.unsubscribe,
            query(sub + 3, "{ again }"),
        ]);
        expect(posted.slice(9).map((p) => [p.data.id, p.data.payload])).toEqual([
            ["one", { kind: "closed" }],
        ]);
        say(first, result(sub + 2, 9, 200, "one's"));
        say(first, result(sub + 3, 9, 200, "two's"));
        expect(posted.slice(10).map((p) => [p.data.id, p.data.payload.body])).toEqual(
            [["two", "two's"]],
        );

        // The page can stop it: the socket stays, with nothing asked of it.
        ask("two");
        expect(await sent(first, 8, 1)).toEqual([PYTHON.unsubscribe]);
        say(first, events(10, sub + 3, mine));
        expect(posted.slice(11).map((p) => [p.data.id, p.data.payload])).toEqual([
            ["two", { kind: "closed" }],
        ]);
        expect(first.closed).toBe(false);

        // The socket closing by itself (a refused token, a node gone) is
        // told, and the next request opens another, which is nobody's until
        // it is told whose it is.
        ask("three", "{ q }");
        expect(await sent(first, 9, 1)).toEqual([query(sub + 4, "{ q }")]);
        first.onclose!();
        ask("four", "{ q }");
        const second = await socketNo(2);
        second.onopen!();
        expect(second.sent).toEqual([
            toHex(request({ token: "tok2" })),
            query(sub + 5, "{ q }"),
        ]);
        // So is a message that cannot be read, and that socket is closed.
        say(second, message([9], [8], u32(1), u32(1)));
        expect(second.closed).toBe(true);
        // Nobody signed in: no token is sent on a new socket.
        token = undefined;
        ask("five", "{ q }");
        const third = await socketNo(3);
        third.onopen!();
        expect(third.sent).toEqual([query(sub + 6, "{ q }")]);
        // A reset before the result is told at once.
        say(third, reset(9));
        expect(posted.slice(12).map((p) => [p.data.id, p.data.payload])).toEqual([
            ["three", { kind: "closed" }],
            ["four", { kind: "closed" }],
            ["five", { kind: "reset", block: 9 }],
        ]);

        // A node with no place for the socket answers the query and then
        // closes it with the code for that: the page is told the answer,
        // and then that this is why nothing more will come.
        const from = posted.length;
        ask("six", "{ q }");
        expect(await sent(third, 1, 2)).toEqual([
            PYTHON.unsubscribe,
            query(sub + 7, "{ q }"),
        ]);
        say(third, result(sub + 7, 11, 200, "as of 11"));
        third.onclose!({ code: 1013 });
        expect(posted.slice(from).map((p) => [p.data.id, p.data.payload])).toEqual([
            ["five", { kind: "closed" }],
            ["six", { kind: "result", block: 11, status: 200, body: "as of 11" }],
            ["six", { kind: "closed", full: true }],
        ]);

        // A request that is not a query or a stop is not taken at all.
        const taken = (data: object) =>
            handlers[0].checkType({ type: "OWN_EVENTS_REQUEST", ...data });
        expect(taken({ id: "six", action: "query", query: "{ q }" })).toBe(true);
        expect(taken({ id: "six", action: "stop" })).toBe(true);
        expect(taken({ id: "six", action: "query" })).toBe(false);
        expect(taken({ id: "six", action: "query", query: 1 })).toBe(false);
        expect(taken({ id: "six", action: "subscribe" })).toBe(false);
        expect(taken({ action: "stop" })).toBe(false);

        // Nothing but bytes went to the node, the token in none of what
        // went to the page, and all of that to the page's origin.
        expect(JSON.stringify(posted)).not.toContain("tok");
        expect(posted.every((p) => p.target === PAGE)).toBe(true);
        vi.unstubAllGlobals();
    });
});

// The request once more, to read what was sent; the test may use psio directly.
const psio = await import("../../../../../external/psio/js/src/index");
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

// THE NODE NO LONGER TAKES THE TOKEN A SOCKET SAID: it closes the socket with a code of its own (token-ended.ts). A new
// socket that said the same token would be closed the same way, and here it is the PAGE that asks again, on a timer
// of its own. (The node is stood in for: the number is written out as it sends it.)
describe("a socket the node closed because it no longer takes the token it said (4401)", () => {
    const PAGE = "https://myapp.psibase.localhost";
    const ENDED = { code: 4401 };
    const CLOSED = { kind: "closed" };

    /** This frame's relay anew (its socket and what it remembers are the module's), a page that asks and a node stood in for. */
    const fresh = async () => {
        vi.resetModules();
        FakeSocket.all = [];
        vi.stubGlobal("WebSocket", FakeSocket);
        const own = await import("./own-events");
        const { request } = await own.ownEventsCodec();
        const posted: { id: string; payload: unknown }[] = [];
        vi.spyOn(window.parent, "postMessage").mockImplementation(((data: any) =>
            void posted.push({ id: data.id, payload: data.payload })) as any);
        const handlers: CallHandler[] = [];
        /** The token a turn finds now, and how many turns were made. */
        const who = { token: "tok" as string | undefined, turns: 0 };
        own.registerOwnEvents(handlers, async (origin) => {
            who.turns += 1;
            return { app: "myapp", origin, token: who.token };
        });
        /** The page asks (no query: to stop), and it is waited for: a new socket, or something told to the page. */
        const ask = async (id: string, query?: string) => {
            const before = FakeSocket.all.length + posted.length;
            handlers[0].dispatch({
                data: buildOwnEventsRequest(id, query),
                origin: PAGE,
            } as MessageEvent);
            await vi.waitFor(() =>
                expect(FakeSocket.all.length + posted.length).toBeGreaterThan(before),
            );
        };
        const token = (said: string) => toHex(request({ token: said }));
        const query = (sub: number, text: string) =>
            toHex(request({ query: { sub, service: MINE, body: text } }));
        return { own, posted, who, ask, token, query };
    };
    afterEach(() => {
        vi.restoreAllMocks();
        vi.unstubAllGlobals();
    });

    it("the page is told `closed` as for any close; asked again, a turn reads the token anew, and while it is the SAME one NO socket is made: the page is told `closed` at once, however often it asks. With ANOTHER token (the person signed in again) the next ask makes a socket, which says that one", async () => {
        const t = await fresh();
        await t.ask("one", "{ q }");
        const first = FakeSocket.all[0];
        first.onopen!();
        expect(first.sent).toEqual([t.token("tok"), t.query(1, "{ q }")]);
        first.onclose!(ENDED);
        expect(t.posted).toEqual([{ id: "one", payload: CLOSED }]);

        for (const id of ["two", "three", "four"]) await t.ask(id, "{ q }");
        expect(FakeSocket.all).toHaveLength(1);
        expect(t.posted.slice(1)).toEqual([
            { id: "two", payload: CLOSED },
            { id: "three", payload: CLOSED },
            { id: "four", payload: CLOSED },
        ]);
        expect(t.who.turns).toBe(4);

        t.who.token = "tok2";
        await t.ask("five", "{ q }");
        expect(FakeSocket.all).toHaveLength(2);
        FakeSocket.all[1].onopen!();
        expect(FakeSocket.all[1].sent).toEqual([t.token("tok2"), t.query(2, "{ q }")]);
    });

    it("what was refused stays refused: after a socket as NOBODY came and went (signed out meanwhile), the same token still makes none", async () => {
        const t = await fresh();
        await t.ask("one", "{ q }");
        FakeSocket.all[0].onopen!();
        FakeSocket.all[0].onclose!(ENDED);

        // Nobody signed in: a socket is made as before, and no token is said on it.
        t.who.token = undefined;
        await t.ask("two", "{ q }");
        expect(FakeSocket.all).toHaveLength(2);
        const second = FakeSocket.all[1];
        second.onopen!();
        expect(second.sent).toEqual([t.query(2, "{ q }")]);
        second.onclose!({ code: 1006 });

        t.who.token = "tok";
        await t.ask("three", "{ q }");
        expect(FakeSocket.all).toHaveLength(2);
        expect(t.posted.at(-1)).toEqual({ id: "three", payload: CLOSED });
    });

    it("what is remembered is the token the SOCKET said, whatever request is live when it closes: with none live (the page had stopped), the next ask with that token makes no socket", async () => {
        const t = await fresh();
        await t.ask("one", "{ q }");
        const first = FakeSocket.all[0];
        first.onopen!();
        // The page stops: the socket stays, as whoever it was.
        await t.ask("one");
        expect(first.closed).toBe(false);
        first.onclose!(ENDED);

        await t.ask("two", "{ q }");
        expect(FakeSocket.all).toHaveLength(1);
        expect(t.posted.at(-1)).toEqual({ id: "two", payload: CLOSED });
    });

    it("a socket that said TWO users' tokens leaves open which of them the close is for: NOTHING is remembered on a doubt, so a token the node may well take is never rested. The next socket says one token only: closed the same way, that one is remembered", async () => {
        const t = await fresh();
        await t.ask("one", "{ q }");
        const first = FakeSocket.all[0];
        first.onopen!();
        // Somebody else signs in: the same socket is told their token.
        t.own.ownEventsTokenIs("tok2");
        expect(first.sent.slice(2)).toEqual([t.token("tok2"), t.query(2, "{ q }")]);
        first.onclose!(ENDED);

        t.who.token = "tok2";
        await t.ask("two", "{ q }");
        expect(FakeSocket.all).toHaveLength(2);
        const second = FakeSocket.all[1];
        second.onopen!();
        expect(second.sent[0]).toBe(t.token("tok2"));
        second.onclose!(ENDED);
        await t.ask("three", "{ q }");
        expect(FakeSocket.all).toHaveLength(2);
        expect(t.posted.at(-1)).toEqual({ id: "three", payload: CLOSED });

        // Nor was the first one's other token remembered.
        t.who.token = "tok";
        await t.ask("four", "{ q }");
        expect(FakeSocket.all).toHaveLength(3);
    });

    it("being told it is nobody's is no second user: a socket that said one token and was then signed out, closed with the code, has that ONE token remembered; and nobody still gets a socket", async () => {
        const t = await fresh();
        await t.ask("one", "{ q }");
        const first = FakeSocket.all[0];
        first.onopen!();
        t.own.ownEventsTokenIs(undefined);
        expect(first.sent.slice(2)).toEqual([t.token(""), t.query(2, "{ q }")]);
        first.onclose!(ENDED);

        // As nobody: a socket, as ever.
        t.who.token = undefined;
        await t.ask("two", "{ q }");
        expect(FakeSocket.all).toHaveLength(2);
        FakeSocket.all[1].onopen!();
        FakeSocket.all[1].onclose!({ code: 1006 });

        // With the one token the first socket said: none.
        t.who.token = "tok";
        await t.ask("three", "{ q }");
        expect(FakeSocket.all).toHaveLength(2);
        expect(t.posted.at(-1)).toEqual({ id: "three", payload: CLOSED });
    });

    // (The two below hold what was there before: each is red only with its fault planted.)
    it("any OTHER close remembers nothing: closed with another code, with none, or by a node with no place for it, the next ask with the same token makes a socket", async () => {
        const t = await fresh();
        let sockets = 0;
        for (const event of [{ code: 1006 }, undefined, { code: 1013 }, { code: 4400 }]) {
            await t.ask(`request ${sockets}`, "{ q }");
            expect(FakeSocket.all).toHaveLength(++sockets);
            const socket = FakeSocket.all[sockets - 1];
            socket.onopen!();
            expect(socket.sent[0]).toBe(t.token("tok"));
            socket.onclose!(event);
        }
        await t.ask("last", "{ q }");
        expect(FakeSocket.all).toHaveLength(sockets + 1);
    });

    it("NO message carries both a token and a query: the token goes alone, so that a token the node refuses takes the whole socket with it", async () => {
        const t = await fresh();
        await t.ask("one", "{ q }");
        const first = FakeSocket.all[0];
        first.onopen!();
        // Another user, then nobody, then a new request as a third: all on the one socket.
        t.own.ownEventsTokenIs("tok2");
        t.own.ownEventsTokenIs(undefined);
        t.who.token = "tok3";
        await t.ask("two", "{ again }");
        const read = () => first.sent.map((hex) => Sent.decode(fromHex(hex)));
        // Until the new request's query is out (the fourth).
        await vi.waitFor(() => expect(read().map((m) => m.query?.sub)).toContain(4));
        expect(read().filter((m) => m.token !== null && m.query !== null)).toEqual([]);
        expect(
            read()
                .filter((m) => m.token !== null)
                .map((m) => m.token),
        ).toEqual(["tok", "tok2", "", "tok3"]);
        expect(
            read()
                .filter((m) => m.query !== null)
                .map((m) => m.query!.sub),
        ).toEqual([1, 2, 3, 4]);
        expect(FakeSocket.all).toHaveLength(1);
    });
});
