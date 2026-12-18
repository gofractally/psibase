// `live` of common-lib's `clientPlugin()` (the page's side of a live query): the query goes to the supervisor's
// frame as BYTES, every answer is handed to the page as bytes, the stop is said to the frame, and after the stop or
// the end nothing more is handed on.
import { afterEach, describe, expect, it, vi } from "vitest";

type Item = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };

/** A page with the host-only frame ready (a stand-in that records what is posted to it), as on-session.test.ts. `answers`: what the frame said it answers. */
const page = async (answers: string[] = ["session", "network-name", "live"]) => {
    vi.resetModules();
    const { CLIENT_HOST_PROTOCOL, CLIENT_HOST_READY, buildClientPluginMessage, clientPlugin } = await import("@psibase/common-lib");
    document.getElementById("iframe-client-host")?.remove();
    const posted: any[] = [];
    const frame = { postMessage: (message: unknown) => void posted.push(message) };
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
    say({ type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL, answers });
    for (let i = 0; i < 20 && posted.length === 0; ++i) await new Promise((r) => setTimeout(r, 1));
    const channel = posted[0].channel as string;
    /** The frame says `payload` on the page's channel. */
    const back = (payload: object) => say(buildClientPluginMessage(channel, payload as never));
    const of = (action: string) => posted.filter((m) => m.action === action);
    return { plugin, posted, of, back, say, channel };
};
const turns = () => new Promise((r) => setTimeout(r, 5));
const BYTES = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28, 0xfe]);

describe("clientPlugin().live", () => {
    afterEach(() => document.getElementById("iframe-client-host")?.remove());

    it("asks the frame with the query's bytes (a copy, as they were), hands on every answer in bytes, and after the stop says so to the frame and hands on nothing", async () => {
        const p = await page();
        const items: Item[] = [];
        const ends: (string | undefined)[] = [];
        const mine = new Uint8Array(BYTES);
        const stop = p.plugin.live(mine, (item) => items.push(item), (error) => ends.push(error));
        // (What the caller does with its own array afterwards changes nothing.)
        mine.fill(7);
        await turns();
        const asked = p.of("live");
        expect(asked).toHaveLength(1);
        expect(asked[0].query).toBeInstanceOf(Uint8Array);
        expect([...asked[0].query]).toEqual([...BYTES]);
        // (It names no app and no method: an id and bytes.)
        expect(Object.keys(asked[0]).sort()).toEqual(["action", "channel", "id", "query", "type"]);
        const id = asked[0].id as number;
        const first = new Uint8Array([1, 0xff, 0, 0x80]);
        p.back({ kind: "live", id, block: 5, pending: false, followed: true, answer: first });
        p.back({ kind: "live", id, block: 6, pending: true, followed: false, answer: new Uint8Array([2]) });
        expect(items).toHaveLength(2);
        expect(items[0].answer).toBeInstanceOf(Uint8Array);
        expect(items[0]).toEqual({ block: 5, pending: false, followed: true, answer: first });
        expect(items[1]).toEqual({ block: 6, pending: true, followed: false, answer: new Uint8Array([2]) });
        // An answer of another query's number is not this one's.
        p.back({ kind: "live", id: id + 100, block: 7, pending: false, followed: true, answer: new Uint8Array([3]) });
        expect(items).toHaveLength(2);
        stop();
        expect(p.of("live-stop")).toEqual([expect.objectContaining({ id })]);
        p.back({ kind: "live", id, block: 8, pending: false, followed: true, answer: new Uint8Array([4]) });
        p.back({ kind: "live-end", id, message: "late" });
        expect(items).toHaveLength(2);
        expect(ends).toEqual([]);
        // Stopped twice: said once.
        stop();
        expect(p.of("live-stop")).toHaveLength(1);
    });

    it("tells the end once: with the words where there are some, with nothing where the plugin ended it; nothing is handed on after, and no stop is said", async () => {
        const p = await page();
        const items: Item[] = [];
        const ends: (string | undefined)[] = [];
        const stopA = p.plugin.live(BYTES, (item) => items.push(item), (error) => ends.push(error));
        p.plugin.live(BYTES, (item) => items.push(item), (error) => ends.push(error));
        await turns();
        const [a, b] = p.of("live").map((m) => m.id as number);
        p.back({ kind: "live-end", id: a, message: "too many live queries are open on this page (64): stop one first" });
        p.back({ kind: "live-end", id: b });
        p.back({ kind: "live-end", id: a, message: "again" });
        expect(ends).toEqual(["too many live queries are open on this page (64): stop one first", undefined]);
        p.back({ kind: "live", id: a, block: 1, pending: false, followed: true, answer: new Uint8Array([1]) });
        expect(items).toEqual([]);
        stopA();
        expect(p.of("live-stop")).toEqual([]);
    });

    it("ends in words, and stops the query at the frame, when what comes is not bytes or is more than an answer may be", async () => {
        const { LIVE_ITEM_MAX_BYTES } = await import("@psibase/common-lib");
        expect(LIVE_ITEM_MAX_BYTES).toBe(8 * 1024 * 1024);
        const p = await page();
        const seen: string[] = [];
        const open = () => {
            p.plugin.live(BYTES, (item) => seen.push(`item ${item.answer.byteLength}`), (error) => seen.push(`end ${error}`));
        };
        open();
        open();
        open();
        open();
        await turns();
        const [hex, big, whole, odd] = p.of("live").map((m) => m.id as number);
        p.back({ kind: "live", id: hex, block: 1, pending: false, followed: true, answer: "00ff80" });
        p.back({ kind: "live", id: big, block: 1, pending: false, followed: true, answer: new Uint8Array(LIVE_ITEM_MAX_BYTES + 1) });
        p.back({ kind: "live", id: whole, block: 1, pending: false, followed: true, answer: new Uint8Array(LIVE_ITEM_MAX_BYTES) });
        p.back({ kind: "live", id: odd, block: "1", pending: false, followed: true, answer: new Uint8Array(1) });
        const words = "end what came for the live query is not an answer of one (or is more than 8 MiB)";
        expect(seen).toEqual([words, words, `item ${LIVE_ITEM_MAX_BYTES}`, words]);
        expect(p.of("live-stop").map((m) => m.id)).toEqual([hex, big, odd]);
    });

    it("of a query that is not bytes, or is more than one may be, asks the frame nothing and ends in words", async () => {
        const { LIVE_QUERY_MAX_BYTES } = await import("@psibase/common-lib");
        expect(LIVE_QUERY_MAX_BYTES).toBe(64 * 1024);
        const p = await page();
        const ends: (string | undefined)[] = [];
        p.plugin.live(new Uint8Array(LIVE_QUERY_MAX_BYTES + 1), () => undefined, (error) => ends.push(error));
        p.plugin.live("00ff" as unknown as Uint8Array, () => undefined, (error) => ends.push(error));
        p.plugin.live(new Uint8Array(LIVE_QUERY_MAX_BYTES), () => undefined, (error) => ends.push(error));
        await turns();
        expect(ends).toEqual(["a live query is bytes, at most 65536 of them", "a live query is bytes, at most 65536 of them"]);
        expect(p.of("live").map((m) => m.query.byteLength)).toEqual([LIVE_QUERY_MAX_BYTES]);
    });

    it("of a frame that did not say it answers live queries asks it nothing and ends in words", async () => {
        const p = await page(["session", "network-name"]);
        const ends: (string | undefined)[] = [];
        p.plugin.live(BYTES, () => undefined, (error) => ends.push(error));
        await turns();
        expect(ends).toEqual(["this supervisor has no live queries"]);
        expect(p.of("live")).toEqual([]);
    });

    it("is told ended when the session the page was talking to is over; a query opened after is another", async () => {
        const p = await page();
        const ends: (string | undefined)[] = [];
        const items: Item[] = [];
        p.back({ kind: "state", state: { status: "live", reason: "", user: "alice", service: "tokens", session: 5 } });
        p.plugin.live(BYTES, (item) => items.push(item), (error) => ends.push(error));
        await turns();
        const id = p.of("live")[0].id as number;
        p.back({ kind: "state", state: { status: "live", reason: "", user: "alice", service: "tokens", session: 6 } });
        expect(ends).toEqual(["the session ended (another account, or the plugin was started again)"]);
        p.back({ kind: "live", id, block: 1, pending: false, followed: true, answer: new Uint8Array([1]) });
        expect(items).toEqual([]);
    });

    it("a page that leaves closes its channel, which is what stops every query it has open", async () => {
        const p = await page();
        p.plugin.live(BYTES, () => undefined);
        await turns();
        window.dispatchEvent(new Event("pagehide"));
        expect(p.of("close")).toHaveLength(1);
    });

    it("a handler that throws does not end the query", async () => {
        const p = await page();
        const items: Item[] = [];
        const quiet = vi.spyOn(console, "error").mockImplementation(() => undefined);
        p.plugin.live(BYTES, (item) => {
            items.push(item);
            if (items.length === 1) throw new Error("the page's own");
        });
        await turns();
        const id = p.of("live")[0].id as number;
        p.back({ kind: "live", id, block: 1, pending: false, followed: true, answer: new Uint8Array([1]) });
        p.back({ kind: "live", id, block: 2, pending: false, followed: true, answer: new Uint8Array([2]) });
        expect(items.map((i) => i.block)).toEqual([1, 2]);
        quiet.mockRestore();
    });
});
