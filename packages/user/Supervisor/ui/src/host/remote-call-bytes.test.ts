// @vitest-environment node
// THE BYTE VALUES OF A PAGE'S CALL BETWEEN A FRAME AND THE HOST ITS USER'S TABS SHARE (remote.ts): they reach the
// host and the reply's come back as BYTES, through ports that copy as a MessagePort does (the structured clone).
import { describe, expect, it } from "vitest";

import type { Beside } from "./beside";
import type { Channel, ClientHost, Payload } from "./host";
import { type FromHost, type Port, type ToHost, remoteHost, serveHost, transferOf } from "./remote";

const pair = () => {
    let toHost: ((m: ToHost) => void) | undefined;
    let toFrame: ((m: FromHost) => void) | undefined;
    const crossed: { toHost: ToHost[]; toFrame: FromHost[]; handedOver: number } = { toHost: [], toFrame: [], handedOver: 0 };
    const host: Port<ToHost, FromHost> = {
        post: (m) => {
            const transfer = transferOf(m);
            crossed.handedOver += transfer.length;
            const copy = structuredClone(m, { transfer });
            crossed.toFrame.push(copy);
            void Promise.resolve().then(() => toFrame?.(copy));
        },
        onMessage: (h) => (toHost = h),
    };
    const frame: Port<FromHost, ToHost> = {
        post: (m) => {
            const copy = structuredClone(m);
            crossed.toHost.push(copy);
            void Promise.resolve().then(() => toHost?.(copy));
        },
        onMessage: (h) => (toFrame = h),
    };
    return { host, frame, crossed };
};
const turns = () => new Promise((r) => setTimeout(r, 5));
const MARK = "00112233445566778899AABBCCDDEEFF";
const BYTES = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28, 0xfe]);

const setup = (typed = false) => {
    const called: { channel: Channel; id: number; method: string; args: string | Uint8Array; beside: Beside | undefined; count: number }[] = [];
    const connect = serveHost(
        async () =>
            ({
                attach: () => undefined,
                detach: () => undefined,
                schema: (channel: Channel, id: number) => channel.send({ kind: "reply", id, ok: true, json: "", packed: BYTES.slice() }),
                call: (...given: [Channel, number, string, string | Uint8Array, Beside | undefined]) => void called.push({ channel: given[0], id: given[1], method: given[2], args: given[3], beside: given[4], count: given.length }),
                notBelow: () => undefined,
                end: () => undefined,
            }) as unknown as ClientHost,
        () => undefined,
    );
    const ports = pair();
    connect(ports.host);
    const frame = remoteHost(ports.frame, { t: "hello", user: "alice", token: "t", chain: "c", siblingTemplate: "https://x-app-placeholder.example/", lock: "L" }, async () => ({ id: "" }), async () => "t", () => undefined);
    const got: Payload[] = [];
    const page: Channel = { app: "shop", ...(typed ? { page: true, packed: true as const } : {}), send: (payload) => void got.push(payload) };
    frame.attach(page);
    return { frame, page, got, called, crossed: ports.crossed };
};

describe("the byte values of a page's call between a frame and the shared host (remote.ts)", () => {
    it("reach the host as the bytes the page gave, beside the JSON, on the page's channel", async () => {
        const s = setup();
        const json = `{"image":"${MARK}00000000"}`;
        s.frame.call(s.page, 3, "put", json, { marker: MARK, bytes: [BYTES] });
        await turns();
        expect(s.called).toHaveLength(1);
        const { channel, id, method, args, beside } = s.called[0];
        expect([channel.app, id, method, args]).toEqual(["shop", 3, "put", json]);
        expect(beside!.marker).toBe(MARK);
        expect(beside!.bytes[0]).toBeInstanceOf(Uint8Array);
        expect([...beside!.bytes[0]]).toEqual([...BYTES]);
        // What crossed the port: bytes in the message itself, and no text or number of them.
        const crossed = s.crossed.toHost.find((m) => m.t === "call") as Extract<ToHost, { t: "call" }>;
        expect(crossed.beside!.bytes[0]).toBeInstanceOf(Uint8Array);
        expect(JSON.stringify({ ...crossed, beside: undefined })).not.toMatch(/255|00FF80|00ff80/);
    });

    it("a call without byte values crosses as the message it was", async () => {
        const s = setup();
        s.frame.call(s.page, 4, "name", "{}");
        await turns();
        expect(s.crossed.toHost.find((m) => m.t === "call")).toEqual({ t: "call", ch: "1", id: 4, method: "name", args: "{}" });
        expect(s.called[0].beside).toBeUndefined();
    });

    it("the reply's byte values come back to the page as bytes, handed over to the frame and not copied", async () => {
        const s = setup();
        s.frame.call(s.page, 3, "put", "{}", { marker: MARK, bytes: [BYTES] });
        await turns();
        const first = new Uint8Array([1, 0xff, 0, 0x80]);
        const second = new Uint8Array([9]);
        const back = { marker: "F".repeat(32), bytes: [first, second] };
        s.called[0].channel.send({ kind: "reply", id: 3, ok: true, json: `["${back.marker}00000000","${back.marker}00000001"]`, beside: back });
        await turns();
        expect(s.got).toHaveLength(1);
        const reply = s.got[0] as Extract<Payload, { kind: "reply"; ok: true }>;
        expect(reply.json).toBe(`["${back.marker}00000000","${back.marker}00000001"]`);
        expect(reply.beside!.marker).toBe(back.marker);
        expect(reply.beside!.bytes[0]).toBeInstanceOf(Uint8Array);
        expect(reply.beside!.bytes.map((b) => [...b])).toEqual([[1, 0xff, 0, 0x80], [9]]);
        // Handed over: the host's own arrays are empty now.
        expect(s.crossed.handedOver).toBe(2);
        expect([first.byteLength, second.byteLength]).toEqual([0, 0]);
    });

    it("a reply with nothing beside it, and a refusal, hand nothing over", async () => {
        expect(transferOf({ t: "payload", ch: "1", payload: { kind: "reply", id: 1, ok: true, json: "1" } } as FromHost)).toEqual([]);
        expect(transferOf({ t: "payload", ch: "1", payload: { kind: "reply", id: 1, ok: false, source: "host", message: "no" } } as FromHost)).toEqual([]);
    });
});

it("transfers a schema through the shared host on the open channel", async () => {
    const s = setup(true);
    s.frame.schema(s.page, 10);
    await turns();
    expect(s.crossed.toHost.find((m) => m.t === "schema")).toEqual({ t: "schema", ch: "1", id: 10 });
    expect(s.got).toEqual([{ kind: "reply", id: 10, ok: true, json: "", packed: BYTES }]);
    expect(s.crossed.handedOver).toBe(1);
});

it("carries a typed channel and PSSZ requests across real structured clones", async () => {
    const s = setup(true);
    s.frame.call(s.page, 2, "read", BYTES);
    await turns();
    expect(s.called[0]).toMatchObject({ channel: { packed: true, page: true, app: "shop" }, args: BYTES, id: 2 });
    expect(s.called[0].args).not.toBe(BYTES);
    const answer = BYTES.slice();
    s.called[0].channel.send({ kind: "reply", ok: true, id: 2, packed: answer, json: "" });
    await turns();
    expect(answer.length).toBe(0);
    expect(s.got.at(-1)).toEqual({ kind: "reply", ok: true, id: 2, packed: BYTES, json: "" });
    expect(s.crossed.handedOver).toBe(1);
});
