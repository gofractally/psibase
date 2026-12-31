// `call` of common-lib's `clientPlugin()` (the page's side) WITH BYTE VALUES: a `Uint8Array` among the arguments goes
// to the supervisor's frame as BYTES beside the JSON, and a reply's byte values are handed to the page as
// `Uint8Array`, each at its place. A call without any is the message it was.
import { afterEach, describe, expect, it, vi } from "vitest";

const page = async () => {
    vi.resetModules();
    const { CLIENT_HOST_PROTOCOL, CLIENT_HOST_READY, buildClientPluginMessage, clientPlugin } = await import("@psibase/common-lib");
    document.getElementById("iframe-client-host")?.remove();
    const posted: any[] = [];
    const handed: Transferable[][] = [];
    const frame = { postMessage: (message: unknown, _to: string, transfer: Transferable[] = []) => void (posted.push(message), handed.push(transfer)) };
    const create = document.createElement.bind(document);
    const spy = vi.spyOn(document, "createElement").mockImplementation(((tag: string, options?: ElementCreationOptions) => {
        if (tag !== "iframe") return create(tag, options);
        const element = create("div");
        let src = "";
        Object.defineProperty(element, "src", { get: () => src, set: (v: string) => (src = v) });
        Object.defineProperty(element, "contentWindow", { get: () => frame });
        return element;
    }) as typeof document.createElement);
    const plugin = clientPlugin();
    spy.mockRestore();
    const element = document.getElementById("iframe-client-host") as HTMLIFrameElement;
    const origin = new URL(element.src).origin;
    const say = (data: unknown) => window.dispatchEvent(new MessageEvent("message", { data, origin, source: frame as unknown as Window }));
    say({ type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL, answers: ["session", "network-name", "live"] });
    for (let i = 0; i < 20 && posted.length === 0; ++i) await new Promise((r) => setTimeout(r, 1));
    const channel = posted[0].channel as string;
    const back = (payload: object) => say(buildClientPluginMessage(channel, payload as never));
    const calls = () => posted.map((m, i) => ({ m, transfer: handed[i] })).filter((c) => c.m.action === "call");
    return { plugin, calls, back };
};
const turns = () => new Promise((r) => setTimeout(r, 5));
const BYTES = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28, 0xfe]);

describe("clientPlugin().call with byte values", () => {
    afterEach(() => document.getElementById("iframe-client-host")?.remove());

    it("posts each Uint8Array beside the JSON as bytes (a copy, as it was, handed over), its marker at its place", async () => {
        const p = await page();
        const mine = new Uint8Array(BYTES);
        void p.plugin.call("set_picture" as never, { image: mine, content_type: "image/png" } as never).catch(() => undefined);
        mine.fill(7);
        await turns();
        const [{ m, transfer }] = p.calls();
        expect(Object.keys(m).sort()).toEqual(["action", "args", "beside", "channel", "id", "method", "type"]);
        expect(m.beside.marker).toMatch(/^[0-9A-F]{32}$/);
        expect(m.args).toBe(`{"image":"${m.beside.marker}00000000","content_type":"image/png"}`);
        expect(m.beside.bytes).toHaveLength(1);
        expect(m.beside.bytes[0]).toBeInstanceOf(Uint8Array);
        expect([...m.beside.bytes[0]]).toEqual([...BYTES]);
        // (THAT buffer and no other: `toEqual` finds any two ArrayBuffers equal.)
        expect(transfer.map((handed) => handed === m.beside.bytes[0].buffer)).toEqual([true]);
        // No text and no number of the bytes is in the message.
        // (What is random text is taken out first, for it may hold any digits: the marker, and the page's channel.)
        expect(JSON.stringify({ ...m, beside: undefined, channel: undefined }).split(m.beside.marker).join("")).not.toMatch(/255|00FF80|00ff80|"0":/);
    });

    it("a call without a Uint8Array is the message it was: its JSON and nothing beside", async () => {
        const p = await page();
        void p.plugin.call("save" as never, { profile: { display_name: "A" }, hex: "00FF" } as never).catch(() => undefined);
        void p.plugin.call("none" as never).catch(() => undefined);
        await turns();
        const calls = p.calls();
        expect(Object.keys(calls[0].m).sort()).toEqual(["action", "args", "channel", "id", "method", "type"]);
        expect(calls[0].m.args).toBe(`{"profile":{"display_name":"A"},"hex":"00FF"}`);
        expect(calls[1].m.args).toBe("{}");
        expect(calls.map((c) => c.transfer)).toEqual([[], []]);
    });

    it("a reply's byte values are handed to the page as the Uint8Array they came as, each at its place; a reply with none beside is its JSON", async () => {
        const p = await page();
        const first = p.plugin.call("turned" as never, { image: BYTES } as never) as Promise<any>;
        const second = p.plugin.call("name" as never) as Promise<any>;
        await turns();
        const [a, b] = p.calls().map((c) => c.m.id as number);
        const marker = "F".repeat(32);
        const image = new Uint8Array([1, 0xff, 0, 0x80]);
        p.back({ kind: "reply", id: a, ok: true, json: `{"name":"me","image":"${marker}00000000","hex":"00FF"}`, beside: { marker, bytes: [image] } });
        p.back({ kind: "reply", id: b, ok: true, json: `{"image":"${marker}00000000"}` });
        const got = await first;
        expect(got.image).toBe(image);
        expect(got).toEqual({ name: "me", image, hex: "00FF" });
        expect(await second).toEqual({ image: `${marker}00000000` });
    });

    it("a reply whose byte values are not bytes, or that names one that did not come, rejects in words", async () => {
        const p = await page();
        const marker = "F".repeat(32);
        const asked = [1, 2, 3].map(() => (p.plugin.call("turned" as never, { image: BYTES } as never) as Promise<unknown>).then(() => "resolved", (e: Error & { source?: string }) => `${e.source}: ${e.message}`));
        await turns();
        const ids = p.calls().map((c) => c.m.id as number);
        p.back({ kind: "reply", id: ids[0], ok: true, json: `"${marker}00000000"`, beside: { marker, bytes: [[1, 2]] } });
        p.back({ kind: "reply", id: ids[1], ok: true, json: `"${marker}00000000"`, beside: { marker, bytes: ["0102"] } });
        p.back({ kind: "reply", id: ids[2], ok: true, json: `"${marker}00000003"`, beside: { marker, bytes: [new Uint8Array(1)] } });
        expect(await Promise.all(asked)).toEqual([
            "host: what came with the answer is not its byte values (or is more than 8 MiB)",
            "host: what came with the answer is not its byte values (or is more than 8 MiB)",
            "host: the answer names a byte value that did not come with it",
        ]);
    });

    it("more than 8 MiB of byte values together rejects with bad-arguments, in words, and nothing is posted", async () => {
        const p = await page();
        const half = new Uint8Array(4 * 1024 * 1024);
        const error = await (p.plugin.call("put" as never, { a: half, b: half, c: new Uint8Array(1) } as never) as Promise<unknown>).then(
            () => undefined,
            (e: Error & { code?: string; source?: string }) => e,
        );
        expect([error?.source, error?.code, error?.message]).toEqual(["host", "bad-arguments", "the byte values of a call are at most 8388608 bytes together (8 MiB)"]);
        await turns();
        expect(p.calls()).toEqual([]);
    });
});
