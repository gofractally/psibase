// @vitest-environment node
// THE BYTE VALUES OF A PAGE'S CALL in the host (host.ts `call`, `process`; beside.ts): they go to the broker as the
// bytes the page gave, beside the JSON, and the reply's come back to the page as bytes. A call without any is the
// call it was. The broker here is a stand-in that records (the real one: live-wasm.test.ts and
// rust/psibase_broker/tests/beside.rs).
import { describe, expect, it } from "vitest";

import { type Beside, CALL_BYTES_MAX, CALL_BYTES_MAX_VALUES, isBeside, transferOfBeside } from "./beside";
import type { Outcome, Outside } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload } from "./host";
import { DOCK_APP } from "./origin";
import { channelOf } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 0));
const none = (more: Partial<Outcome> = {}): Outcome => ({ error: null, request: 0, hostCalls: [], outside: [], log: [], nextDeadline: 0, ...more });
const MARK = "00112233445566778899AABBCCDDEEFF";
/** Bytes that are no text: what a hop that made text of them would not give back. */
const BYTES = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28, 0xfe]);

const made = (docked = false) => {
    const host = new ClientHost({ user: "alice", chain: "c0ffee", session: 7, now: () => 1000, setTimeout: () => undefined, clearTimeout: () => undefined, log: () => undefined } as unknown as HostDeps);
    const asked: { how: string; app: string; method: string; json: string; beside?: Beside; shown?: boolean; request: number }[] = [];
    let last = 40;
    let refuse: string | undefined;
    const take = (how: string) => (app: string, method: string, json: string) => (asked.push({ how, app, method, json, request: ++last }), none({ request: last }));
    const broker = {
        call: take("call"),
        callShown: take("callShown"),
        callBeside: (app: string, method: string, json: string, beside: Beside, shown: boolean) => {
            if (refuse !== undefined) return none({ error: refuse });
            asked.push({ how: "callBeside", app, method, json, beside, shown, request: ++last });
            return none({ request: last });
        },
        listen: () => undefined,
    };
    const inner = host as unknown as { broker: unknown; plugins: Map<string, Promise<boolean>>; channels: Set<Channel>; process(outcome: Outcome): void };
    inner.broker = broker;
    const page = (app: string) => {
        const got: Payload[] = [];
        const channel: Channel = channelOf({ app, send: (payload) => void got.push(payload), ...(docked ? { shell: DOCK_APP } : {}) });
        inner.plugins.set(app, Promise.resolve(true));
        inner.channels.add(channel);
        return { channel, got };
    };
    const says = (request: number, app: string, more: Partial<Outside>) => inner.process(none({ outside: [{ to: `${app}/view`, from: app, inReplyTo: request, method: "ok", json: "null", ...more }] }));
    return { host, page, says, asked, refuseNext: (why: string) => (refuse = why) };
};

describe("the byte values of a page's call (host.ts `call`)", () => {
    it("go to the broker beside the JSON as the bytes the page gave; the reply's byte values go to the page as bytes", async () => {
        const h = made();
        const shop = h.page("shop");
        const beside = { marker: MARK, bytes: [BYTES, new Uint8Array(0)] };
        const json = `{"image":"${MARK}00000000","thumb":"${MARK}00000001"}`;
        h.host.call(shop.channel, 3, "put", json, beside);
        await turns();
        expect(h.asked).toHaveLength(1);
        const asked = h.asked[0];
        expect([asked.how, asked.app, asked.method, asked.json, asked.shown]).toEqual(["callBeside", "shop", "put", json, false]);
        expect(asked.beside!.marker).toBe(MARK);
        expect(asked.beside!.bytes[0]).toBeInstanceOf(Uint8Array);
        expect(asked.beside!.bytes.map((b) => [...b])).toEqual([[...BYTES], []]);
        const back = { marker: "F".repeat(32), bytes: [new Uint8Array([1, 0xff, 0, 0x80])] };
        h.says(asked.request, "shop", { json: `{"image":"${back.marker}00000000"}`, beside: back });
        expect(shop.got).toHaveLength(1);
        const reply = shop.got[0] as Extract<Payload, { kind: "reply"; ok: true }>;
        expect(reply).toEqual({ kind: "reply", id: 3, ok: true, json: `{"image":"${back.marker}00000000"}`, beside: back });
        expect(reply.beside!.bytes[0]).toBeInstanceOf(Uint8Array);
        // (THAT buffer and no other: `toEqual` finds any two ArrayBuffers equal.)
        expect(transferOfBeside(reply.beside).map((handed) => handed === back.bytes[0].buffer)).toEqual([true]);
    });

    it("a call without byte values is the call it was, and its reply has nothing beside it", async () => {
        const h = made();
        const shop = h.page("shop");
        h.host.call(shop.channel, 4, "name", `{"a":"00FF"}`);
        await turns();
        expect(h.asked.map((a) => [a.how, a.json, a.beside])).toEqual([["call", `{"a":"00FF"}`, undefined]]);
        h.says(h.asked[0].request, "shop", { json: `"00FF"` });
        expect(shop.got).toEqual([{ kind: "reply", id: 4, ok: true, json: `"00FF"` }]);
        expect(Object.keys(shop.got[0])).not.toContain("beside");
    });

    it("through the dock a call with byte values is shown as one without is", async () => {
        const h = made(true);
        const shop = h.page("shop");
        h.host.call(shop.channel, 1, "put", `{"image":"${MARK}00000000"}`, { marker: MARK, bytes: [BYTES] });
        h.host.call(shop.channel, 2, "name", "{}");
        await turns();
        expect(h.asked.map((a) => [a.how, a.shown])).toEqual([
            ["callBeside", true],
            ["callShown", undefined],
        ]);
    });

    it("what is not byte values as they are carried is refused in words, and the broker is not asked", async () => {
        const h = made();
        const shop = h.page("shop");
        const bad: unknown[] = [
            { marker: MARK, bytes: ["00ff"] },
            { marker: MARK, bytes: [[0, 255]] },
            { marker: MARK, bytes: [new ArrayBuffer(2)] },
            { marker: MARK.toLowerCase(), bytes: [BYTES] },
            { marker: MARK, bytes: [new Uint8Array(CALL_BYTES_MAX / 2), new Uint8Array(CALL_BYTES_MAX / 2), new Uint8Array(1)] },
            { marker: MARK, bytes: Array(CALL_BYTES_MAX_VALUES + 1).fill(new Uint8Array(1)) },
            null,
        ];
        for (const [i, beside] of bad.entries()) h.host.call(shop.channel, i, "put", "{}", beside as Beside);
        await turns();
        expect(h.asked).toEqual([]);
        expect(shop.got).toHaveLength(bad.length);
        for (const got of shop.got) expect(got).toMatchObject({ kind: "reply", ok: false, source: "host", code: "bad-arguments", message: "the byte values of a call are bytes, at most 8388608 of them together (8 MiB)" });
        // (Exactly the most is carried.)
        expect(isBeside({ marker: MARK, bytes: [new Uint8Array(CALL_BYTES_MAX / 2), new Uint8Array(CALL_BYTES_MAX / 2)] })).toBe(true);
        expect(isBeside({ marker: MARK, bytes: Array(CALL_BYTES_MAX_VALUES).fill(new Uint8Array(1)) })).toBe(true);
    });

    it("the broker's refusal (a byte value where the method takes none) is the page's answer, in its words", async () => {
        const h = made();
        const shop = h.page("shop");
        h.refuseNext("the arguments of name(a: string): a byte value was sent where text is taken");
        h.host.call(shop.channel, 9, "name", `{"a":"${MARK}00000000"}`, { marker: MARK, bytes: [BYTES] });
        await turns();
        expect(shop.got).toEqual([{ kind: "reply", id: 9, ok: false, source: "host", code: "bad-arguments", message: "the arguments of name(a: string): a byte value was sent where text is taken" }]);
    });
});
