// A PAGE'S LIVE QUERY THROUGH THE DOCK (carry.ts): carried on the page's own channel to the app the dock made its
// frame for, the query and every answer as BYTES; what is not bytes, or is over the size, is not carried, in words.
import { describe, expect, it } from "vitest";

import { CARRIES, LIVE_ITEM_MAX_BYTES, LIVE_QUERY_MAX_BYTES, MESSAGE, NOT_CARRIED, REQUEST, carrier } from "./carry";

const made = () => {
    const posted: Record<string, unknown>[] = [];
    const told: { page: number; message: { channel: string; payload: Record<string, unknown> }; transfer: Transferable[] | undefined }[] = [];
    const state = { parted: false };
    const carry = carrier({
        parted: () => state.parted,
        unpublished: () => undefined,
        post: (m) => void posted.push(m as Record<string, unknown>),
        tell: (page, message, transfer) => void told.push({ page, message: message as { channel: string; payload: Record<string, unknown> }, transfer }),
        who: () => "alice",
        present: () => undefined,
        dismiss: () => undefined,
        serves: () => true,
        asks: () => true,
        device: () => undefined,
    });
    return { carry, posted, told, state };
};
const ask = (action: string, more: object = {}, channel = "c1") => ({ type: REQUEST, channel, action, ...more });
const back = (channel: string, payload: object) => ({ type: MESSAGE, channel, payload });
const BYTES = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28, 0xfe]);

describe("a page's live query through the dock", () => {
    it("the dock says that it carries live queries", () => expect(CARRIES).toContain("live"));

    it("goes on the page's own channel (the app is the dock's word, whatever the page names) with its bytes as they came; a stop follows", () => {
        const { carry, posted } = made();
        carry.from(1, "tokens", ask("open"));
        carry.from(1, "tokens", ask("live", { id: 4, query: BYTES, app: "exchange", view: "exchange", method: "x" }));
        carry.from(1, "tokens", ask("live-stop", { id: 4, app: "exchange" }));
        expect(posted.slice(1)).toEqual([
            { type: REQUEST, channel: "tokens:1:c1", action: "live", id: 4, query: BYTES },
            { type: REQUEST, channel: "tokens:1:c1", action: "live-stop", id: 4 },
        ]);
        expect(posted[1].query).toBeInstanceOf(Uint8Array);
        // (The same bytes, not a text of them.)
        expect(posted[1].query).toBe(BYTES);
    });

    it("an answer comes back to the page that asked, in bytes, handed over; its end with the words", () => {
        const { carry, told } = made();
        carry.from(1, "tokens", ask("open"));
        carry.from(2, "exchange", ask("open"));
        const answer = new Uint8Array([1, 0xff, 0, 0x80]);
        carry.back(back("tokens:1:c1", { kind: "live", id: 4, block: 7, pending: true, followed: false, answer, more: "not carried" }));
        expect(told).toHaveLength(1);
        expect(told[0].page).toBe(1);
        expect(told[0].message).toEqual({ type: MESSAGE, channel: "c1", payload: { kind: "live", id: 4, block: 7, pending: true, followed: false, answer } });
        expect(told[0].message.payload.answer).toBe(answer);
        // (THAT buffer and no other: `toEqual` finds any two ArrayBuffers equal.)
        expect(told[0].transfer?.map((handed) => handed === answer.buffer)).toEqual([true]);
        carry.back(back("tokens:1:c1", { kind: "live-end", id: 4, message: "timed out" }));
        expect(told[1].message.payload).toEqual({ kind: "live-end", id: 4, message: "timed out" });
        // On a channel no page of the dock's opened: nobody is told.
        carry.back(back("tokens:9:c1", { kind: "live", id: 4, block: 7, pending: true, followed: true, answer: new Uint8Array(1) }));
        expect(told).toHaveLength(2);
    });

    it("an answer that is not bytes, or is more than one may be, is not handed on: the page is told the end in words and the supervisor that nobody waits", () => {
        const { carry, posted, told } = made();
        carry.from(1, "tokens", ask("open"));
        const words = "what came for the live query is not an answer of one (or is more than 8 MiB)";
        const bad: object[] = [
            { answer: "00ff80" },
            { answer: new Uint8Array(LIVE_ITEM_MAX_BYTES + 1) },
            { answer: [0, 255] },
            { answer: BYTES, block: "7" },
            { answer: BYTES, pending: "no" },
            { answer: BYTES, followed: undefined },
            { answer: BYTES, followed: "yes" },
        ];
        bad.forEach((more, n) => carry.back(back("tokens:1:c1", { kind: "live", id: 10 + n, block: 7, pending: false, followed: true, ...more })));
        expect(told.map((t) => t.message.payload)).toEqual(bad.map((_, n) => ({ kind: "live-end", id: 10 + n, message: words })));
        expect(posted.slice(1)).toEqual(bad.map((_, n) => ({ type: REQUEST, channel: "tokens:1:c1", action: "live-stop", id: 10 + n })));
        // At the size itself it is handed on.
        carry.back(back("tokens:1:c1", { kind: "live", id: 20, block: 7, pending: false, followed: true, answer: new Uint8Array(LIVE_ITEM_MAX_BYTES) }));
        expect(told.at(-1)!.message.payload.kind).toBe("live");
        expect(LIVE_ITEM_MAX_BYTES).toBe(8 * 1024 * 1024);
    });

    it("a query that is not bytes, or is more than one may be, is not carried, and the page is told in words; one on a channel that is not open, or while the dock carries for nobody, is answered ended too", () => {
        const { carry, posted, told, state } = made();
        carry.from(1, "tokens", ask("live", { id: 1, query: BYTES }));
        expect(told.at(-1)!.message.payload).toEqual({ kind: "live-end", id: 1, message: NOT_CARRIED });
        carry.from(1, "tokens", ask("open"));
        const words = `a live query is bytes, at most ${LIVE_QUERY_MAX_BYTES} of them`;
        for (const [n, query] of ["00ff80", new Uint8Array(LIVE_QUERY_MAX_BYTES + 1), [0, 255], undefined].entries()) {
            carry.from(1, "tokens", ask("live", { id: 2 + n, query }));
            expect(told.at(-1)!.message).toEqual({ type: MESSAGE, channel: "c1", payload: { kind: "live-end", id: 2 + n, message: words } });
        }
        expect(posted.map((m) => m.action)).toEqual(["open"]);
        carry.from(1, "tokens", ask("live", { id: 9, query: new Uint8Array(LIVE_QUERY_MAX_BYTES) }));
        expect(posted.map((m) => m.action)).toEqual(["open", "live"]);
        expect(LIVE_QUERY_MAX_BYTES).toBe(64 * 1024);
        state.parted = true;
        carry.from(1, "tokens", ask("live", { id: 10, query: BYTES }));
        expect(told.at(-1)!.message.payload).toEqual({ kind: "live-end", id: 10, message: NOT_CARRIED });
        expect(posted).toHaveLength(2);
    });

    it("a page that goes has its channel closed at the supervisor, which is what stops its live queries there", () => {
        const { carry, posted } = made();
        carry.from(1, "tokens", ask("open"));
        carry.from(1, "tokens", ask("live", { id: 4, query: BYTES }));
        carry.gone(1);
        expect(posted.at(-1)).toEqual({ type: REQUEST, channel: "tokens:1:c1", action: "close" });
    });
});
