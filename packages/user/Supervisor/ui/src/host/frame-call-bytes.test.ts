// THE BYTE VALUES OF A PAGE'S CALL AT THE SUPERVISOR'S FRAME (frame.ts `handle`): WHICH APP'S PLUGIN is called is the
// frame's word, from the origin of the window that posted; the byte values go to the host as they came, and a
// reply's to the page's window as the host sent them, handed over. What is not byte values is not a request.
// (The host here is a stand-in that records; the host itself: host-call-bytes.test.ts.)
import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { beforeAll, describe, expect, it, vi } from "vitest";

import type { Beside } from "./beside";
import type { Channel } from "./host";

type Call = { channel: Channel; id: number; method: string; args: string | Uint8Array; beside: Beside | undefined };
const hosts = vi.hoisted(() => ({ made: [] as { calls: unknown[] }[] }));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        seen = { calls: [] as Call[] };
        constructor() {
            hosts.made.push(this.seen);
        }
        attach() {}
        detach() {}
        schema(channel: Channel, id: number) {
            channel.send({ kind: "reply", id, ok: true, json: "", packed: BYTES.slice() });
        }
        call(channel: Channel, id: number, method: string, args: string | Uint8Array, beside?: Beside) {
            this.seen.calls.push({ channel, id, method, args, beside });
        }
        notBelow() {}
        end() {}
    },
}));

const NETWORK = "net.example:8443";
const turns = () => new Promise((r) => setTimeout(r, 20));
const until = async (there: () => boolean) => {
    for (let i = 0; i < 250 && !there(); ++i) await turns();
};
const MARK = "00112233445566778899AABBCCDDEEFF";
const BYTES = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28, 0xfe]);

const pageWindow = () => {
    const got: { message: any; to: string; transfer: Transferable[] }[] = [];
    return { got, window: { postMessage: (message: unknown, to: string, transfer: Transferable[] = []) => void got.push({ message, to, transfer }) } as unknown as Window };
};

let handle: (event: MessageEvent) => void;
beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    const { createClientPluginHost } = await import("./frame");
    const frame = createClientPluginHost({ identity: async () => ({ user: undefined, token: undefined }), submit: async () => ({ block: 0, floor: 0 }) }, Promise.resolve("c0ffee"));
    handle = frame.handle;
});
const from = (app: string, source: Window, more: object) => handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel: "c", ...more }, origin: `https://${app}.${NETWORK}`, source } as unknown as MessageEvent);
const callsOf = () => hosts.made.flatMap((h) => h.calls) as Call[];

describe("the byte values of a page's call at the supervisor's frame (frame.ts)", () => {
    it("go to the host as they came, for the app of the page's ORIGIN whatever the message says; a reply's go to the page's window as bytes, handed over", async () => {
        const shop = pageWindow();
        from("shop", shop.window, { action: "open" });
        await turns();
        const json = `{"image":"${MARK}00000000"}`;
        from("shop", shop.window, { action: "call", id: 5, method: "put", args: json, beside: { marker: MARK, bytes: [BYTES] }, app: "board", view: "board", service: "board" });
        await until(() => callsOf().length > 0);
        const call = callsOf()[0];
        expect([call.channel.app, call.id, call.method, call.args]).toEqual(["shop", 5, "put", json]);
        expect(call.beside!.marker).toBe(MARK);
        // (The same bytes, not a text of them.)
        expect(call.beside!.bytes[0]).toBe(BYTES);
        const first = new Uint8Array([1, 0xff, 0, 0x80]);
        const back = { marker: "F".repeat(32), bytes: [first] };
        call.channel.send({ kind: "reply", id: 5, ok: true, json: `"${back.marker}00000000"`, beside: back });
        await turns();
        const told = shop.got.filter((g) => g.message.payload?.kind === "reply");
        expect(told).toHaveLength(1);
        expect(told[0].to).toBe(`https://shop.${NETWORK}`);
        expect(told[0].message).toEqual({ type: CLIENT_PLUGIN_MESSAGE, channel: "c", payload: { kind: "reply", id: 5, ok: true, json: `"${back.marker}00000000"`, beside: back } });
        expect(told[0].message.payload.beside.bytes[0]).toBe(first);
        expect(told[0].transfer).toEqual([first.buffer]);
        // A reply with nothing beside it hands nothing over.
        call.channel.send({ kind: "reply", id: 6, ok: true, json: "1" });
        await turns();
        expect(shop.got.at(-1)!.transfer).toEqual([]);
    });

    it("a call whose byte values are text, a list of numbers or over the most is not a request: the host is not called", async () => {
        const shop = pageWindow();
        from("store", shop.window, { action: "open" });
        await turns();
        const before = callsOf().length;
        for (const bytes of ["00ff80", [0, 255, 128], new ArrayBuffer(3), new Uint8Array(8 * 1024 * 1024 + 1)]) from("store", shop.window, { action: "call", id: 7, method: "put", args: "{}", beside: { marker: MARK, bytes: [bytes] } });
        from("store", shop.window, { action: "call", id: 7, method: "put", args: "{}", beside: { marker: "not one", bytes: [] } });
        await turns();
        await turns();
        expect(callsOf().length).toBe(before);
        // (And one that has none is called as before, with nothing beside.)
        from("store", shop.window, { action: "call", id: 8, method: "name", args: "{}" });
        await until(() => callsOf().length > before);
        expect(callsOf().at(-1)).toMatchObject({ id: 8, method: "name", args: "{}", beside: undefined });
    });
});

it("binds packed calls and replies to the opening window, origin and account", async () => {
    const page = pageWindow(), foreign = pageWindow();
    from("reads", page.window, { action: "open", packed: true });
    await turns();
    from("reads", foreign.window, { action: "call", id: 40, method: "read", args: BYTES });
    from("reads", page.window, { action: "call", id: 42, method: "read", args: BYTES, as: "bob" });
    from("reads", page.window, { action: "call", id: 43, method: "read", args: BYTES, beside: { marker: MARK, bytes: [] } });
    from("reads", page.window, { action: "call", id: 44, method: "read", args: BYTES, app: "other" });
    await turns();
    const sent = callsOf().filter((call) => call.channel.app === "reads");
    expect(sent).toHaveLength(1);
    expect(sent[0]).toMatchObject({ id: 44, args: BYTES, channel: { app: "reads", page: true, packed: true } });
    expect(foreign.got).toEqual([]);
    expect(page.got.map((p) => p.message.payload)).toEqual(expect.arrayContaining([
        expect.objectContaining({ id: 42, ok: false, code: "another-account" }),
    ]));
    const bytes = BYTES.slice();
    sent[0].channel.send({ kind: "reply", id: 44, ok: true, json: "", packed: bytes });
    await turns();
    expect(page.got.at(-1)?.transfer).toEqual([bytes.buffer]);
});

it("only answers requests for the schema of the page’s own plugin on its open channel", async () => {
    const page = pageWindow(), foreign = pageWindow();
    from("docs", page.window, { action: "open", packed: true });
    await turns();
    from("docs", foreign.window, { action: "schema", id: 40 });
    from("docs", page.window, { action: "schema", id: 41, app: "other" });
    from("docs", page.window, { action: "schema", id: 42 });
    await turns();
    const replies = page.got.filter((p) => p.message.payload?.kind === "reply");
    expect(replies.map((p) => p.message.payload)).toEqual([{ kind: "reply", id: 42, ok: true, json: "", packed: BYTES }]);
    expect(replies[0].transfer).toEqual([replies[0].message.payload.packed.buffer]);
    expect(foreign.got).toEqual([]);
});
