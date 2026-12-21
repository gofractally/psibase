// The message with a block's events, as each of the Supervisor's three
// readers reads it (gofractally/psibase#2659: its last member is the
// block's time). The bytes are the file every node's tests hold their
// writer against, doc/consensus/vectors/events-of-block.json, written out
// by hand from the layout.
import { describe, expect, it } from "vitest";

import vectors from "../../../../../doc/consensus/vectors/events-of-block.json";
import { socketCodec } from "./host/codec";
import { liveCodec } from "./live/psio";
import { ownEventsCodec } from "./own-events";

const fromHex = (hex: string) =>
    Uint8Array.from(hex.match(/../g) ?? [], (byte) => parseInt(byte, 16));
const buffer = (hex: string) => fromHex(hex).buffer as ArrayBuffer;

// The same two messages as a node wrote them before the time was a member:
// [1][12][block][sub][12] and the list. (5, 6, no events; and 5, 6 with
// one body of one byte, which is no UiEventBody and need not be.)
const BEFORE = [
    "010c00000005000000060000000c000000",
    "010c00000005000000060000000c00000004000000" + "07",
];

describe("the message with a block's events (doc/consensus/vectors/events-of-block.json)", () => {
    it("has two messages, one with events and one without, and a time that is no small number by chance", () => {
        expect(vectors.messages.map((m) => m.bodies.length)).toEqual([3, 0]);
        expect(vectors.messages[0].time).toBe(1766102400);
        expect(vectors.messages[0].time).not.toBe(vectors.messages[0].block);
    });

    it("the host's reader (host/codec.ts) gives the block, the subscription, the time and each body as its bytes", () => {
        for (const m of vectors.messages)
            expect(socketCodec.unpack(buffer(m.hex))).toEqual({
                type: "events",
                block: m.block,
                sub: m.sub,
                time: m.time,
                bodies: m.bodies.map(fromHex),
            });
        for (const hex of BEFORE) expect(() => socketCodec.unpack(buffer(hex))).toThrow();
    });

    it("the home page's feed (live/psio.ts) reads the same", async () => {
        const codec = await liveCodec();
        for (const m of vectors.messages)
            expect(codec.unpack(buffer(m.hex))).toEqual({
                type: "events",
                block: m.block,
                sub: m.sub,
                time: m.time,
                bodies: m.bodies.map(fromHex),
            });
        for (const hex of BEFORE) expect(() => codec.unpack(buffer(hex))).toThrow();
    });

    it("a page's own events (own-events.ts) are read from it, and the page is given no time", async () => {
        const { read } = await ownEventsCodec();
        const service = BigInt(vectors.serviceNumber);
        for (const m of vectors.messages)
            expect(read(buffer(m.hex), service)).toEqual({
                sub: m.sub,
                message: { kind: "events", block: m.block, bodies: m.bodies.map(fromHex) },
            });
        for (const hex of BEFORE) expect(() => read(buffer(hex), service)).toThrow();
    });

    it("the block's own event gives the host the time in whole seconds", () => {
        // UiEventBody(transact, the block event's bit, BlockEvent{7, 1766102400999999 us, ...})
        const u = (n: bigint, size: number) => Array.from({ length: size }, (_, i) => Number((n >> BigInt(8 * i)) & 255n));
        const transact = 0x1234n;
        const blockEvent = [...u(88n, 1), ...u(7n, 4), ...u(1766102400999999n, 8), ...u(0n, 8), ...u(0n, 4), ...Array(64).fill(0)];
        const body = new Uint8Array([...u(18n, 2), ...u(transact, 8), ...u(1n << 55n, 8), ...u(18n, 2), ...blockEvent]);
        expect(socketCodec.blockEvent(body, transact)).toEqual({ block: 7, time: 1766102400 });
        expect(socketCodec.blockEvent(body, transact + 1n)).toBeUndefined();
    });
});
