// TWO CLOSES OF THE NODE'S THAT ARE NEITHER A LOSS NOR THE TOKEN'S END
// (../socket-closes.ts), on the home feed's socket.
//   4403  the node refused a message for what the PAGE that opened the
//         socket may ask: no socket is made again for as long as the frame
//         lives, by this socket or by one made after it.
//   1012  the chain goes on from another branch: a connection the node had
//         said is subscribed is made again at once, on no clock; one it
//         never said so of takes the wait of a loss.
// THE NODE IS STOOD IN FOR HERE: each code is written out as the node sends
// it, never read from the code under test.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Connection, createLiveSocket as CreateLiveSocket } from "./socket";

class FakeSocket {
    static all: FakeSocket[] = [];
    closed = false;
    binaryType = "";
    onopen?: (() => void) | null;
    onmessage?: ((message: { data: ArrayBuffer }) => void) | null;
    onclose?: ((event?: { code?: number; reason?: string }) => void) | null;
    onerror?: (() => void) | null;
    constructor(readonly url: string) {
        FakeSocket.all.push(this);
    }
    send() {}
    close() {
        this.closed = true;
    }
}

/** What the node closes a socket with whose page may not ask what a message named: the code, and the rule's own words. */
const NODE_WORDS = `{"error":"a page may not ask another app's host; use /proxy/<service>/ on its own host"}`;
const REFUSED = { code: 4403, reason: NODE_WORDS };
/** What the node closes a socket with whose token was looked at in a block of a branch that is left. */
const SWITCHED = { code: 1012, reason: "branch switched" };

let createLiveSocket: typeof CreateLiveSocket;
/** A FRAME OF ITS OWN: the rest after a 4403 is the frame's, so what one frame was refused is not another's. */
const frame = async () => {
    FakeSocket.all = [];
    vi.resetModules();
    ({ createLiveSocket } = await import("./socket"));
};
beforeEach(async () => {
    vi.stubGlobal("WebSocket", FakeSocket);
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    await frame();
});
afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/** One socket of the frame, and what its holder was told. */
const one = () => {
    const states: Connection[] = [];
    const told = { refused: 0, switched: 0 };
    const socket = createLiveSocket(
        // (Bytes that stand for nothing are the node's word that the socket is subscribed.)
        { pack: () => new Uint8Array(1), unpack: () => ({ type: "subscribed", block: 7 }) } as never,
        () => 1n,
        {
            state: (state) => void states.push(state),
            message: () => undefined,
            refused: () => void (told.refused += 1),
            switched: () => void (told.switched += 1),
        },
        () => "admission",
    );
    return { socket, states, told };
};
/** `fake` is open, and the node said it is subscribed. */
const kept = (fake: FakeSocket) => {
    fake.onopen!();
    fake.onmessage!({ data: new ArrayBuffer(1) });
};
/** The console is the one place the number and the node's words go: kept quiet here, and read. */
const quiet = () => vi.spyOn(console, "warn").mockImplementation(() => undefined);

describe("the feed's socket the node closed for what its page may ask (4403)", () => {
    it("is NOT MADE AGAIN: the page's word is `lost`, as at any loss, the socket is let go of, and NOTHING is scheduled", () => {
        quiet();
        const s = one();
        s.socket.open();
        kept(FakeSocket.all[0]);
        FakeSocket.all[0].onclose!(REFUSED);
        expect(s.states).toEqual(["connecting", "open", "lost"]);
        expect(FakeSocket.all[0].closed).toBe(true);
        expect(vi.getTimerCount()).toBe(0);
    });

    it("the same at the hello, where the node says no `subscribed` first", () => {
        quiet();
        const s = one();
        s.socket.open();
        FakeSocket.all[0].onopen!();
        FakeSocket.all[0].onclose!(REFUSED);
        expect(vi.getTimerCount()).toBe(0);
    });

    it("THE REST IS THE FRAME'S: `open` asked again connects nothing, and neither does another socket made in this frame afterwards", () => {
        quiet();
        const s = one();
        s.socket.open();
        kept(FakeSocket.all[0]);
        FakeSocket.all[0].onclose!(REFUSED);
        s.socket.open();
        expect(FakeSocket.all).toHaveLength(1);
        const next = one();
        next.socket.open();
        vi.advanceTimersByTime(3_600_000);
        expect(FakeSocket.all).toHaveLength(1);
    });

    it("whoever asks it to open while it rests is told `lost`, not left at nothing", () => {
        quiet();
        const s = one();
        s.socket.open();
        kept(FakeSocket.all[0]);
        FakeSocket.all[0].onclose!(REFUSED);
        const next = one();
        next.socket.open();
        expect(next.states).toEqual(["lost"]);
    });

    it("nobody is asked for a token, and nobody is told of a branch: signing in again does not change what a page may ask", () => {
        quiet();
        const s = one();
        s.socket.open();
        kept(FakeSocket.all[0]);
        FakeSocket.all[0].onclose!(REFUSED);
        expect(s.told).toEqual({ refused: 0, switched: 0 });
    });

    it("the number and the node's words go to the console, once", () => {
        const warned = quiet();
        const s = one();
        s.socket.open();
        kept(FakeSocket.all[0]);
        FakeSocket.all[0].onclose!(REFUSED);
        expect(warned.mock.calls.map((call) => call.join(" "))).toEqual([expect.stringContaining(`4403 ${NODE_WORDS}`)]);
    });

    it("is read by its NUMBER alone: 4403 with other words, or none, rests; another code with the rule's words is a loss, made again after its wait", async () => {
        quiet();
        for (const close of [{ code: 4403, reason: "whatever the node says next year" }, { code: 4403 }]) {
            await frame();
            const s = one();
            s.socket.open();
            kept(FakeSocket.all[0]);
            FakeSocket.all[0].onclose!(close);
            expect(vi.getTimerCount(), JSON.stringify(close)).toBe(0);
            s.socket.open();
            expect(FakeSocket.all, JSON.stringify(close)).toHaveLength(1);
        }
        await frame();
        const s = one();
        s.socket.open();
        kept(FakeSocket.all[0]);
        FakeSocket.all[0].onclose!({ code: 1006, reason: NODE_WORDS });
        vi.advanceTimersByTime(1000);
        expect(FakeSocket.all).toHaveLength(2);
    });
});

describe("the feed's socket the node closed because the chain goes on from another branch (1012)", () => {
    it("A CONNECTION THE NODE HAD SAID IS SUBSCRIBED IS MADE AGAIN AT ONCE: the next one is there in the same turn, and nothing is scheduled", () => {
        const s = one();
        s.socket.open();
        kept(FakeSocket.all[0]);
        FakeSocket.all[0].onclose!(SWITCHED);
        expect(FakeSocket.all).toHaveLength(2);
        expect(FakeSocket.all[0].closed).toBe(true);
        expect(vi.getTimerCount()).toBe(0);
    });

    it("its holder is told ONCE that everything asked on it is gone, BEFORE the next connection is under way; the page's word is `connecting`, never `lost`", () => {
        const order: string[] = [];
        const socket = createLiveSocket(
            { pack: () => new Uint8Array(1), unpack: () => ({ type: "subscribed", block: 7 }) } as never,
            () => 1n,
            { state: (state) => void order.push(state), message: () => undefined, switched: () => void order.push("switched") },
        );
        socket.open();
        kept(FakeSocket.all[0]);
        FakeSocket.all[0].onclose!(SWITCHED);
        expect(order).toEqual(["connecting", "open", "switched", "connecting"]);
    });

    it("no token is asked of anybody", () => {
        const s = one();
        s.socket.open();
        kept(FakeSocket.all[0]);
        FakeSocket.all[0].onclose!(SWITCHED);
        expect(s.told.refused).toBe(0);
    });

    it("is no failure of the connection: a real loss that follows waits the first wait (1 s)", () => {
        const s = one();
        s.socket.open();
        kept(FakeSocket.all[0]);
        FakeSocket.all[0].onclose!(SWITCHED);
        FakeSocket.all[1].onopen!();
        FakeSocket.all[1].onclose!({ code: 1006 });
        vi.advanceTimersByTime(1000);
        expect(FakeSocket.all).toHaveLength(3);
    });

    it("ONE THE NODE NEVER SAID IS SUBSCRIBED takes the wait of a loss, which grows: a node that closes every connection so is not asked round and round", () => {
        const s = one();
        s.socket.open();
        FakeSocket.all[0].onopen!();
        FakeSocket.all[0].onclose!(SWITCHED);
        expect(s.states.at(-1)).toBe("lost");
        expect(s.told.switched).toBe(0);
        vi.advanceTimersByTime(999);
        expect(FakeSocket.all).toHaveLength(1);
        vi.advanceTimersByTime(1);
        expect(FakeSocket.all).toHaveLength(2);
        FakeSocket.all[1].onopen!();
        FakeSocket.all[1].onclose!(SWITCHED);
        vi.advanceTimersByTime(1999);
        expect(FakeSocket.all).toHaveLength(2);
    });

    it("THE CONNECTION MADE AGAIN FOR IT is one the node has not said is subscribed: closed so in its turn, it takes the wait of a loss", () => {
        const s = one();
        s.socket.open();
        kept(FakeSocket.all[0]);
        FakeSocket.all[0].onclose!(SWITCHED);
        FakeSocket.all[1].onopen!();
        FakeSocket.all[1].onclose!(SWITCHED);
        expect(FakeSocket.all).toHaveLength(2);
        vi.advanceTimersByTime(1000);
        expect(FakeSocket.all).toHaveLength(3);
    });

    it("is read by its NUMBER alone: 1012 with other words, or none, is made again at once; another code with the words `branch switched` is a loss", () => {
        for (const close of [{ code: 1012, reason: "service restart" }, { code: 1012 }]) {
            FakeSocket.all = [];
            const s = one();
            s.socket.open();
            kept(FakeSocket.all[0]);
            FakeSocket.all[0].onclose!(close);
            expect(FakeSocket.all, JSON.stringify(close)).toHaveLength(2);
            s.socket.close();
        }
        FakeSocket.all = [];
        const s = one();
        s.socket.open();
        kept(FakeSocket.all[0]);
        FakeSocket.all[0].onclose!({ code: 1006, reason: "branch switched" });
        expect(FakeSocket.all).toHaveLength(1);
    });
});
