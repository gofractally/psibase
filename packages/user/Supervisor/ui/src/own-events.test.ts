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

const u32 = (n: number) => [n & 255, (n >> 8) & 255, (n >> 16) & 255, n >>> 24];
const u64 = (n: bigint) =>
    Array.from({ length: 8 }, (_, i) => Number((n >> BigInt(8 * i)) & 255n));
const message = (...parts: number[][]) => new Uint8Array(parts.flat()).buffer;

const MINE = 0x0102030405060708n;
const OTHER = 0x0102030405060709n;

describe("readOwnEvents", () => {
    it("reads subscribed and reset", () => {
        expect(readOwnEvents(message([0], u32(7)), MINE)).toEqual({
            kind: "subscribed",
            block: 7,
        });
        expect(readOwnEvents(message([2], u32(9)), MINE)).toEqual({
            kind: "reset",
            block: 9,
        });
    });

    it("keeps the bodies of the app's own service, in order, and no others", () => {
        const a = [...u64(MINE), 1, 2, 3];
        const other = [...u64(OTHER), 4];
        const b = [...u64(MINE)];
        const short = [1, 2, 3];
        const got = readOwnEvents(
            message(
                [1],
                u32(300),
                u32(4),
                u32(a.length),
                u32(other.length),
                u32(b.length),
                u32(short.length),
                a,
                other,
                b,
                short,
            ),
            MINE,
        );
        expect(got).toEqual({
            kind: "events",
            block: 300,
            bodies: [new Uint8Array(a), new Uint8Array(b)],
        });
    });

    it("refuses what it cannot read", () => {
        expect(() => readOwnEvents(message([0]), MINE)).toThrow();
        expect(() => readOwnEvents(message([3], u32(1)), MINE)).toThrow();
        expect(() => readOwnEvents(message([0], u32(1), [0]), MINE)).toThrow();
        expect(() =>
            readOwnEvents(message([1], u32(1), u32(0xffffffff)), MINE),
        ).toThrow();
        expect(() =>
            readOwnEvents(message([1], u32(1), u32(1), u32(4), [1, 2]), MINE),
        ).toThrow();
        expect(() =>
            readOwnEvents(message([1], u32(1), u32(1), u32(1), [1, 2]), MINE),
        ).toThrow();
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
    it("signs in first, subscribes to the page's app only, posts to the page's origin only, and ends when the user changes", async () => {
        vi.stubGlobal("WebSocket", FakeSocket);
        const PAGE = "https://myapp.psibase.localhost";
        const posted: { data: any; target: unknown }[] = [];
        vi.spyOn(window.parent, "postMessage").mockImplementation(((
            data: any,
            target: unknown,
        ) => void posted.push({ data, target })) as any);
        const handlers: CallHandler[] = [];
        const asked: string[] = [];
        registerOwnEvents(handlers, async (origin) => {
            asked.push(origin);
            return { app: "myapp", origin, token: "tok" };
        });
        const ask = (id: string, action: "subscribe" | "unsubscribe") =>
            handlers[0].dispatch({
                // A page cannot choose the service: anything else it sends
                // along is not looked at.
                data: { ...buildOwnEventsRequest(id, action), service: "other" },
                origin: PAGE,
            } as MessageEvent);
        const socketNo = (n: number) =>
            vi.waitFor(() => {
                expect(FakeSocket.all).toHaveLength(n);
                return FakeSocket.all[n - 1];
            });

        ask("one", "subscribe");
        const first = await socketNo(1);
        expect(asked).toEqual([PAGE]);
        expect(first.url).toMatch(/^wss?:\/\/x-events[.:].*\/subscribe$/);
        first.onopen!();
        expect(first.sent.map((t) => JSON.parse(t))).toEqual([
            { token: "tok" },
            { subscribe: [{ service: "myapp" }] },
        ]);

        const mine = [...u64(accountNumber("myapp")), 7];
        const other = [...u64(accountNumber("other")), 8];
        first.onmessage!({
            data: message(
                [1],
                u32(5),
                u32(2),
                u32(other.length),
                u32(mine.length),
                other,
                mine,
            ),
        });
        expect(posted).toEqual([
            {
                data: {
                    type: "OWN_EVENTS_MESSAGE",
                    id: "one",
                    payload: {
                        kind: "events",
                        block: 5,
                        bodies: [new Uint8Array(mine)],
                    },
                },
                target: PAGE,
            },
        ]);

        // The same user: nothing happens. Signed out: it ends.
        ownEventsTokenIs("tok");
        expect(first.closed).toBe(false);
        ownEventsTokenIs(undefined);
        expect(first.closed).toBe(true);
        expect(posted.at(-1)).toEqual({
            data: {
                type: "OWN_EVENTS_MESSAGE",
                id: "one",
                payload: { kind: "closed" },
            },
            target: PAGE,
        });

        // A new subscription ends the one before it; the page can stop it;
        // a socket that closes by itself (a refused token) says so too.
        ask("two", "subscribe");
        const second = await socketNo(2);
        ask("three", "subscribe");
        const third = await socketNo(3);
        expect(second.closed).toBe(true);
        ask("three", "unsubscribe");
        await vi.waitFor(() => expect(third.closed).toBe(true));
        ask("four", "subscribe");
        const fourth = await socketNo(4);
        fourth.onclose!();
        expect(posted.slice(-4).map((p) => [p.data.id, p.data.payload.kind])).toEqual(
            [
                ["one", "closed"],
                ["two", "closed"],
                ["three", "closed"],
                ["four", "closed"],
            ],
        );
        expect(posted.every((p) => p.target === PAGE)).toBe(true);
        vi.unstubAllGlobals();
    });
});
