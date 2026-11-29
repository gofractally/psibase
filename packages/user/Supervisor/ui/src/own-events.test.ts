// STOPGAP for gofractally/psibase#2311 phase 4: goes with own-events.ts.
import { buildOwnEventsRequest } from "@psibase/common-lib/messaging";
import { describe, expect, it, vi } from "vitest";

import {
    ownEventsTokenIs,
    readOwnEvents,
    registerOwnEvents,
} from "./own-events";
import { accountNumber } from "./sign-in/account-keys";
import { type CallHandler } from "./window-messaging";

const u16 = (n: number) => [n & 255, (n >> 8) & 255];
const u32 = (n: number) => [n & 255, (n >> 8) & 255, (n >> 16) & 255, n >>> 24];
const u64 = (n: bigint) =>
    Array.from({ length: 8 }, (_, i) => Number((n >> BigInt(8 * i)) & 255n));
const text = (s: string) => Array.from(new TextEncoder().encode(s));
const message = (...parts: number[][]) => new Uint8Array(parts.flat()).buffer;
/** An events message: [u8 1][u32 block][u32 sub][u32 n][u32 size]*n [body]*n */
const events = (block: number, sub: number, ...bodies: number[][]) =>
    message(
        [1],
        u32(block),
        u32(sub),
        u32(bodies.length),
        ...bodies.map((b) => u32(b.length)),
        ...bodies,
    );
const result = (sub: number, block: number, status: number, body: string) =>
    message([3], u32(sub), u32(block), u16(status), text(body));

const MINE = 0x0102030405060708n;
const OTHER = 0x0102030405060709n;

describe("readOwnEvents", () => {
    it("reads reset, and subscribed as nothing", () => {
        expect(readOwnEvents(message([0], u32(7)), MINE)).toEqual({});
        expect(readOwnEvents(message([2], u32(9)), MINE)).toEqual({
            message: { kind: "reset", block: 9 },
        });
    });

    it("reads a result: its subscription, block, status and body", () => {
        expect(
            readOwnEvents(result(17, 300, 200, '{"data":"é"}'), MINE),
        ).toEqual({
            sub: 17,
            message: {
                kind: "result",
                block: 300,
                status: 200,
                body: '{"data":"é"}',
            },
        });
        // A refused or unknown query has a status and may have no body.
        expect(readOwnEvents(result(1, 2, 404, ""), MINE).message).toEqual({
            kind: "result",
            block: 2,
            status: 404,
            body: "",
        });
    });

    it("reads a gap", () => {
        expect(readOwnEvents(message([4], u32(17), u32(250)), MINE)).toEqual({
            sub: 17,
            message: { kind: "gap", block: 250 },
        });
    });

    it("keeps the bodies of the app's own service, in order, and no others", () => {
        const a = [...u64(MINE), 1, 2, 3];
        const other = [...u64(OTHER), 4];
        const b = [...u64(MINE)];
        const short = [1, 2, 3];
        expect(readOwnEvents(events(300, 17, a, other, b, short), MINE)).toEqual({
            sub: 17,
            message: {
                kind: "events",
                block: 300,
                bodies: [new Uint8Array(a), new Uint8Array(b)],
            },
        });
    });

    it("refuses what it cannot read", () => {
        const bad = (...parts: number[][]) =>
            expect(() => readOwnEvents(message(...parts), MINE)).toThrow();
        bad([0]);
        bad([5], u32(1), u32(1));
        bad([0], u32(1), [0]);
        bad([2], u32(1), [0]);
        // A result without its status; a gap that is too long
        bad([3], u32(1), u32(1), [0]);
        bad([4], u32(1), u32(1), [0]);
        // Events: no count; more sizes than bytes; a size past the end;
        // bytes after the last body
        bad([1], u32(1), u32(1));
        bad([1], u32(1), u32(1), u32(0xffffffff));
        bad([1], u32(1), u32(1), u32(1), u32(4), [1, 2]);
        bad([1], u32(1), u32(1), u32(1), u32(1), [1, 2]);
    });
});

class FakeSocket {
    static all: FakeSocket[] = [];
    sent: string[] = [];
    closed = false;
    binaryType = "";
    onopen?: () => void;
    onmessage?: ((message: { data: ArrayBuffer }) => void) | null;
    onclose?: (() => void) | null;
    onerror?: (() => void) | null;
    constructor(readonly url: string) {
        FakeSocket.all.push(this);
    }
    send(text: string) {
        this.sent.push(text);
    }
    close() {
        this.closed = true;
    }
}

describe("the relay", () => {
    it("signs in first, queries the page's app only, holds events until the result, posts to the page's origin only, and ends when the user changes", async () => {
        vi.stubGlobal("WebSocket", FakeSocket);
        const PAGE = "https://myapp.psibase.localhost";
        const posted: { data: any; target: unknown }[] = [];
        vi.spyOn(window.parent, "postMessage").mockImplementation(((
            data: any,
            target: unknown,
        ) => void posted.push({ data, target })) as any);
        const handlers: CallHandler[] = [];
        const asked: string[] = [];
        let token: string | undefined = "tok";
        registerOwnEvents(handlers, async (origin) => {
            asked.push(origin);
            return { app: "myapp", origin, token };
        });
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
        const payloads = (from: number) =>
            posted.slice(from).map((p) => p.data.payload);

        ask("one", "{ mine }");
        const first = await socketNo(1);
        expect(asked).toEqual([PAGE]);
        expect(first.url).toMatch(/^wss?:\/\/x-events[.:].*\/subscribe$/);
        first.onopen!();
        const sent = first.sent.map((t) => JSON.parse(t));
        const sub: number = sent[1].query.sub;
        expect(sent).toEqual([
            { token: "tok" },
            {
                query: {
                    sub,
                    service: "myapp",
                    target: "/graphql",
                    body: "{ mine }",
                },
            },
        ]);

        const mine = [...u64(accountNumber("myapp")), 7];
        const other = [...u64(accountNumber("other")), 8];
        const say = (socket: FakeSocket, data: ArrayBuffer) =>
            socket.onmessage!({ data });

        // Before the result: this subscription's events wait; another's,
        // and another's result and gap, are dropped for good.
        say(first, events(6, sub, other, mine));
        say(first, events(6, sub + 1, mine));
        say(first, result(sub + 1, 5, 200, "not mine"));
        say(first, message([4], u32(sub + 1), u32(3)));
        say(first, message([0], u32(5)));
        expect(posted).toEqual([]);

        say(first, result(sub, 5, 200, '{"data":1}'));
        say(first, events(7, sub, mine, mine));
        say(first, events(7, sub + 1, mine));
        expect(payloads(0)).toEqual([
            { kind: "result", block: 5, status: 200, body: '{"data":1}' },
            { kind: "events", block: 6, bodies: [new Uint8Array(mine)] },
            {
                kind: "events",
                block: 7,
                bodies: [new Uint8Array(mine), new Uint8Array(mine)],
            },
        ]);
        expect(posted.every((p) => p.data.id === "one")).toBe(true);
        expect(posted[0].data.type).toBe("OWN_EVENTS_MESSAGE");

        // A reset is the whole socket's; a gap is this subscription's.
        say(first, message([2], u32(8)));
        say(first, message([4], u32(sub), u32(4)));
        expect(payloads(3)).toEqual([
            { kind: "reset", block: 8 },
            { kind: "gap", block: 4 },
        ]);

        // The same user: nothing happens. Signed out: it ends.
        ownEventsTokenIs("tok");
        expect(first.closed).toBe(false);
        ownEventsTokenIs(undefined);
        expect(first.closed).toBe(true);
        expect(payloads(5)).toEqual([{ kind: "closed" }]);

        // Nobody signed in: no token is sent, and the number is a new one.
        token = undefined;
        ask("two", "{ again }");
        const second = await socketNo(2);
        second.onopen!();
        const again = second.sent.map((t) => JSON.parse(t));
        expect(again).toEqual([
            {
                query: {
                    sub: again[0].query.sub,
                    service: "myapp",
                    target: "/graphql",
                    body: "{ again }",
                },
            },
        ]);
        expect(again[0].query.sub).not.toBe(sub);
        // What comes under the old number is dropped.
        say(second, result(sub, 9, 200, "old"));
        say(second, events(10, sub, mine));
        expect(payloads(6)).toEqual([]);
        // A reset before the result is told at once.
        say(second, message([2], u32(9)));
        expect(payloads(6)).toEqual([{ kind: "reset", block: 9 }]);

        // A new request ends the one before it; the page can stop it; a
        // socket that closes by itself (a refused token) says so too, and
        // so does a message that cannot be read.
        ask("three", "{ q }");
        const third = await socketNo(3);
        expect(second.closed).toBe(true);
        ask("three");
        await vi.waitFor(() => expect(third.closed).toBe(true));
        ask("four", "{ q }");
        const fourth = await socketNo(4);
        fourth.onclose!();
        ask("five", "{ q }");
        const fifth = await socketNo(5);
        say(fifth, message([9], u32(1), u32(1)));
        expect(fifth.closed).toBe(true);
        expect(posted.slice(-4).map((p) => [p.data.id, p.data.payload.kind])).toEqual(
            [
                ["two", "closed"],
                ["three", "closed"],
                ["four", "closed"],
                ["five", "closed"],
            ],
        );
        // A request that is not a query or a stop is not taken at all.
        const taken = (data: object) =>
            handlers[0].checkType({ type: "OWN_EVENTS_REQUEST", ...data });
        expect(taken({ id: "six", action: "query", query: "{ q }" })).toBe(true);
        expect(taken({ id: "six", action: "stop" })).toBe(true);
        expect(taken({ id: "six", action: "query" })).toBe(false);
        expect(taken({ id: "six", action: "query", query: 1 })).toBe(false);
        expect(taken({ id: "six", action: "subscribe" })).toBe(false);
        expect(taken({ action: "stop" })).toBe(false);

        expect(posted.every((p) => p.target === PAGE)).toBe(true);
        vi.unstubAllGlobals();
    });
});
