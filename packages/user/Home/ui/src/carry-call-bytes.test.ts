// THE BYTE VALUES OF A PAGE'S CALL THROUGH THE DOCK (carry.ts): carried on the page's own channel to the app the
// dock made its frame for, as BYTES beside the JSON, both ways; what is not byte values, or is over the most, is not
// carried, in words. A call without any is carried as it was.
import { describe, expect, it } from "vitest";

import { CALL_BYTES_MAX, CALL_BYTES_MAX_VALUES, MESSAGE, REQUEST, carrier } from "./carry";

const made = () => {
    const posted: Record<string, unknown>[] = [];
    const told: { page: number; message: { channel: string; payload: Record<string, unknown> }; transfer: Transferable[] | undefined }[] = [];
    const carry = carrier({
        parted: () => false,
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
    return { carry, posted, told };
};
const ask = (action: string, more: object = {}, channel = "c1") => ({ type: REQUEST, channel, action, ...more });
const back = (channel: string, payload: object) => ({ type: MESSAGE, channel, payload });
const MARK = "00112233445566778899AABBCCDDEEFF";
const BYTES = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28, 0xfe]);

describe("the byte values of a page's call through the dock", () => {
    it("the most they may be is what a page's library and the supervisor hold them to", () => expect([CALL_BYTES_MAX, CALL_BYTES_MAX_VALUES]).toEqual([8 * 1024 * 1024, 64]));

    it("go on the page's own channel (the app is the dock's word) with the bytes as they came, beside the JSON", () => {
        const { carry, posted } = made();
        carry.from(1, "profiles", ask("open"));
        const beside = { marker: MARK, bytes: [BYTES, new Uint8Array(0)] };
        const args = `{"image":"${MARK}00000000","thumb":"${MARK}00000001"}`;
        carry.from(1, "profiles", ask("call", { id: 4, method: "set_picture", args, beside, app: "chat", view: "chat" }));
        expect(posted.slice(1)).toEqual([{ type: REQUEST, channel: "profiles:1:c1", action: "call", id: 4, method: "set_picture", args, beside }]);
        // (The same bytes, not a text or a list of them.)
        expect((posted[1].beside as typeof beside).bytes[0]).toBe(BYTES);
    });

    it("a call without byte values is carried as the message it was", () => {
        const { carry, posted } = made();
        carry.from(1, "profiles", ask("open"));
        carry.from(1, "profiles", ask("call", { id: 5, method: "save", args: "{}" }));
        expect(posted[1]).toEqual({ type: REQUEST, channel: "profiles:1:c1", action: "call", id: 5, method: "save", args: "{}" });
        expect(Object.keys(posted[1])).not.toContain("beside");
    });

    it("what is not byte values (text, a list of numbers, a buffer), or is more than 8 MiB together or 64 values, is not carried: the page is told in words", () => {
        const { carry, posted, told } = made();
        carry.from(1, "profiles", ask("open"));
        const half = new Uint8Array(CALL_BYTES_MAX / 2);
        const bad: unknown[] = [
            { marker: MARK, bytes: ["00ff80"] },
            { marker: MARK, bytes: [[0, 255, 128]] },
            { marker: MARK, bytes: [new ArrayBuffer(3)] },
            { marker: MARK, bytes: "00ff80" },
            { marker: MARK.toLowerCase(), bytes: [BYTES] },
            { marker: MARK, bytes: [half, half, new Uint8Array(1)] },
            { marker: MARK, bytes: Array(CALL_BYTES_MAX_VALUES + 1).fill(new Uint8Array(1)) },
            null,
            "bytes",
        ];
        for (const [i, beside] of bad.entries()) carry.from(1, "profiles", ask("call", { id: 10 + i, method: "set_picture", args: "{}", beside }));
        expect(posted).toHaveLength(1);
        expect(told.map((t) => t.message.payload)).toEqual(bad.map((_, i) => ({ kind: "reply", id: 10 + i, ok: false, source: "host", code: "bad-arguments", message: "the byte values of a call are bytes, at most 8388608 of them together (8 MiB)" })));
        // (Exactly the most is carried.)
        carry.from(1, "profiles", ask("call", { id: 30, method: "set_picture", args: "{}", beside: { marker: MARK, bytes: [half, half] } }));
        carry.from(1, "profiles", ask("call", { id: 31, method: "set_picture", args: "{}", beside: { marker: MARK, bytes: Array(CALL_BYTES_MAX_VALUES).fill(new Uint8Array(1)) } }));
        expect(posted).toHaveLength(3);
    });

    it("a reply's byte values come back to the page that asked as bytes, handed over; a reply with none is passed as it was", () => {
        const { carry, told } = made();
        carry.from(1, "profiles", ask("open"));
        carry.from(2, "chat", ask("open"));
        const first = new Uint8Array([1, 0xff, 0, 0x80]);
        const beside = { marker: MARK, bytes: [first, new Uint8Array([9])] };
        const payload = { kind: "reply", id: 4, ok: true, json: `["${MARK}00000000","${MARK}00000001"]`, beside };
        carry.back(back("profiles:1:c1", payload));
        expect(told).toHaveLength(1);
        expect(told[0].page).toBe(1);
        expect(told[0].message).toEqual({ type: MESSAGE, channel: "c1", payload });
        expect((told[0].message.payload.beside as typeof beside).bytes[0]).toBe(first);
        expect(told[0].transfer).toEqual([first.buffer, beside.bytes[1].buffer]);
        carry.back(back("profiles:1:c1", { kind: "reply", id: 5, ok: true, json: "1" }));
        expect(told[1].message.payload).toEqual({ kind: "reply", id: 5, ok: true, json: "1" });
        expect(told[1].transfer).toBeUndefined();
    });

    it("a reply whose byte values are not bytes, or are over the most, is not passed on: the page is told in words", () => {
        const { carry, told } = made();
        carry.from(1, "profiles", ask("open"));
        for (const bytes of [["0102"], [[1, 2]], [new Uint8Array(CALL_BYTES_MAX + 1)]]) carry.back(back("profiles:1:c1", { kind: "reply", id: 4, ok: true, json: `"${MARK}00000000"`, beside: { marker: MARK, bytes } }));
        expect(told.map((t) => t.message.payload)).toEqual(
            Array(3).fill({ kind: "reply", id: 4, ok: false, source: "host", code: "unavailable", message: "what came with the answer is not its byte values (or is more than 8 MiB)" }),
        );
    });
});

describe("packed page calls", () => {
    const channel = "profiles:1:c1";

    it("binds schema and requests to the opened page and carries exact reply and event bytes", () => {
        const { carry, posted, told } = made();
        carry.frameUp(["packed"]);
        carry.from(1, "profiles", ask("open", { packed: true, view: "chat" }));
        carry.from(1, "profiles", ask("schema", { id: 3, app: "chat" }));
        carry.from(1, "profiles", ask("call", { id: 4, method: "get", args: BYTES, view: "chat" }));
        expect(posted[0]).toMatchObject({ channel, view: "profiles", packed: true });
        expect(posted[1]).toEqual({ type: REQUEST, action: "schema", channel, id: 3 });
        expect(posted[2]).toEqual({ type: REQUEST, action: "call", channel, id: 4, method: "get", args: BYTES });
        carry.back(back(channel, { kind: "reply", id: 4, ok: true, packed: BYTES.subarray(1) }));
        carry.back(back(channel, { kind: "event", packed: BYTES }));
        const bytes = told[0].message.payload.packed as Uint8Array;
        expect(bytes).toEqual(BYTES.slice(1));
        expect(bytes.buffer.byteLength).toBe(bytes.length);
        expect(told[0].transfer).toEqual([bytes.buffer]);
        expect(told[1].message.payload.packed).toBe(BYTES);
        expect(told[1].transfer).toEqual([BYTES.buffer]);
    });

    it("rejects mixed, oversized and delegated input without sending to the frame", () => {
        const { carry, posted, told } = made();
        carry.from(1, "profiles", ask("open", { packed: true }));
        for (const extra of [{ args: new Uint8Array(CALL_BYTES_MAX + 1) }, { as: "bob" }, { beside: { marker: MARK, bytes: [BYTES] } }])
            carry.from(1, "profiles", ask("call", { id: 1, method: "get", args: BYTES, ...extra }));
        expect(posted).toHaveLength(1);
        expect(told.map(x => x.message.payload.ok)).toEqual([false, false, false]);
    });

    it("keeps a closed channel closed, including late replies", () => {
        const { carry, posted, told } = made();
        carry.from(1, "profiles", ask("open", { packed: true }));
        carry.from(1, "profiles", ask("close"));
        carry.from(1, "profiles", ask("schema", { id: 8 }));
        carry.back(back(channel, { kind: "reply", id: 9, ok: true, packed: BYTES }));
        expect(posted.map(m => m.action)).toEqual(["open", "close"]);
        expect(told.map(t => t.message.payload)).toEqual([expect.objectContaining({ id: 8, ok: false, code: "unavailable" })]);
    });

    it("returns an error locally when the frame has no packed support", () => {
        const { carry, posted, told } = made();
        carry.frameUp(["signed"]);
        carry.from(1, "profiles", ask("open", { packed: true }));
        carry.from(1, "profiles", ask("schema", { id: 11 }));
        expect(posted.map(m => m.action)).toEqual(["open"]);
        expect(told[0].message.payload).toMatchObject({ id: 11, ok: false, source: "host" });
    });

    it("drops malformed packed events and rejects a reply with two byte formats", () => {
        const { carry, told } = made();
        carry.from(1, "profiles", ask("open", { packed: true }));
        carry.back(back(channel, { kind: "event", packed: "bad" }));
        carry.back(back(channel, { kind: "reply", id: 4, ok: true, packed: BYTES, beside: { marker: MARK, bytes: [BYTES] } }));
        expect(told.map(t => t.message.payload)).toEqual([expect.objectContaining({ id: 4, ok: false, code: "unavailable" })]);
    });
});
