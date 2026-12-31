// A PAGE'S LIVE QUERY AT THE SUPERVISOR'S FRAME (frame.ts `handle`): WHICH APP'S PLUGIN it is opened on is the
// frame's word, from the origin of the window that posted, exactly as for a call; nothing a page says names one.
// The query's bytes go to the host as they came, and an answer's bytes to the page's window as the host sent them.
// (The host here is a stand-in that records; the host itself: host-live.test.ts.)
import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST, LIVE_QUERY_MAX_BYTES } from "@psibase/common-lib/messaging";
import { beforeAll, describe, expect, it, vi } from "vitest";

import type { Channel } from "./host";

const hosts = vi.hoisted(() => ({ made: [] as { attached: unknown[]; detached: unknown[]; lives: unknown[]; stops: unknown[]; calls: unknown[] }[] }));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        seen = { attached: [] as Channel[], detached: [] as Channel[], lives: [] as { channel: Channel; id: number; query: Uint8Array }[], stops: [] as { channel: Channel; id: number }[], calls: [] as { channel: Channel; method: string }[] };
        constructor() {
            hosts.made.push(this.seen);
        }
        attach(channel: Channel) {
            this.seen.attached.push(channel);
        }
        detach(channel: Channel) {
            this.seen.detached.push(channel);
        }
        live(channel: Channel, id: number, query: Uint8Array) {
            this.seen.lives.push({ channel, id, query });
        }
        liveStop(channel: Channel, id: number) {
            this.seen.stops.push({ channel, id });
        }
        call(channel: Channel, _id: number, method: string) {
            this.seen.calls.push({ channel, method });
        }
        notBelow() {}
        end() {}
    },
}));

const NETWORK = "net.example:8443";
const turns = () => new Promise((r) => setTimeout(r, 20));
/** Waits until `there()` (a page's first entry loads the host's code: more than a turn). */
const until = async (there: () => boolean) => {
    for (let i = 0; i < 250 && !there(); ++i) await turns();
};
const BYTES = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28, 0xfe]);

/** A page's window as the frame sees it: what was posted to it, with the origin it was posted for and what was handed over. */
const pageWindow = () => {
    const got: { message: any; to: string; transfer: Transferable[] }[] = [];
    return { got, window: { postMessage: (message: unknown, to: string, transfer: Transferable[] = []) => void got.push({ message, to, transfer }) } as unknown as Window };
};

let handle: (event: MessageEvent) => void;
beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    // (This document's origin, as a browser has it: the frame reads the network from it.)
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    const { createClientPluginHost } = await import("./frame");
    const frame = createClientPluginHost({ identity: async () => ({ user: undefined, token: undefined }), submit: async () => ({ block: 0, floor: 0 }) }, Promise.resolve("c0ffee"));
    handle = frame.handle;
});

/** A message from the page at `app`'s origin, on its channel `c`. */
const from = (app: string, source: Window, more: object) => handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel: "c", ...more }, origin: `https://${app}.${NETWORK}`, source } as unknown as MessageEvent);

describe("a page's live query at the supervisor's frame (frame.ts)", () => {
    it("is opened on the plugin of the app of the page's ORIGIN, whatever the message says, with the query's bytes as they came; a stop and the page's close reach the host", async () => {
        const shop = pageWindow();
        from("shop", shop.window, { action: "open" });
        await turns();
        // (The message names another app in every way a message could: none of it is read.)
        from("shop", shop.window, { action: "live", id: 5, query: BYTES, app: "board", view: "board", service: "board", method: "live" });
        await until(() => hosts.made.some((h) => h.lives.length > 0));
        const host = hosts.made.at(-1)! as { attached: Channel[]; detached: Channel[]; lives: { channel: Channel; id: number; query: Uint8Array }[]; stops: { channel: Channel; id: number }[] };
        expect(host.lives).toHaveLength(1);
        expect(host.lives[0].channel.app).toBe("shop");
        expect(host.lives[0].channel).toBe(host.attached[0]);
        expect(host.lives[0].id).toBe(5);
        expect(host.lives[0].query).toBeInstanceOf(Uint8Array);
        expect([...host.lives[0].query]).toEqual([...BYTES]);
        // An answer goes to the page's window, at the page's origin, in bytes, handed over.
        const answer = new Uint8Array([9, 0xff, 0]);
        host.lives[0].channel.send({ kind: "live", id: 5, block: 4, pending: false, followed: false, answer });
        await turns();
        const told = shop.got.at(-1)!;
        expect(told.to).toBe(`https://shop.${NETWORK}`);
        expect(told.message).toEqual({ type: CLIENT_PLUGIN_MESSAGE, channel: "c", payload: { kind: "live", id: 5, block: 4, pending: false, followed: false, answer: new Uint8Array([9, 0xff, 0]) } });
        // (THE ARRAY THE HOST SENT, not a copy of it: the buffer handed over below is that array's.)
        expect(told.message.payload.answer).toBe(answer);
        // (THAT buffer and no other: `toEqual` finds any two ArrayBuffers equal.)
        expect(told.transfer.map((handed) => handed === answer.buffer)).toEqual([true]);
        // The end's words go on as they are.
        host.lives[0].channel.send({ kind: "live-end", id: 5, message: "timed out" });
        await turns();
        expect(shop.got.at(-1)!.message.payload).toEqual({ kind: "live-end", id: 5, message: "timed out" });
        from("shop", shop.window, { action: "live-stop", id: 5 });
        await turns();
        expect(host.stops).toEqual([{ channel: host.attached[0], id: 5 }]);
        // The page closes: its channel is detached at the host (which stops what it had open).
        from("shop", shop.window, { action: "close" });
        await turns();
        expect(host.detached).toEqual([host.attached[0]]);
    });

    it("from a window that did not open the channel, or on a channel that is not open, nothing is opened", async () => {
        const shop = pageWindow();
        const other = pageWindow();
        from("tokens", shop.window, { action: "open" });
        await until(() => hosts.made.flatMap((h) => h.attached).some((c) => (c as Channel).app === "tokens"));
        const before = hosts.made.flatMap((h) => h.lives).length;
        // Another window of the same origin names the channel; and a page of another app names it.
        from("tokens", other.window, { action: "live", id: 1, query: BYTES });
        from("board", other.window, { action: "live", id: 1, query: BYTES });
        await turns();
        expect(hosts.made.flatMap((h) => h.lives)).toHaveLength(before);
        expect(other.got).toEqual([]);
    });

    it("what is not bytes, or is more than a query may be, is not a request of the page library at all", async () => {
        const { isClientPluginRequest } = await import("@psibase/common-lib/messaging");
        const ask = (query: unknown) => isClientPluginRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "c", action: "live", id: 1, query });
        expect(ask(BYTES)).toBe(true);
        expect(ask(new Uint8Array(LIVE_QUERY_MAX_BYTES))).toBe(true);
        expect(ask(new Uint8Array(LIVE_QUERY_MAX_BYTES + 1))).toBe(false);
        expect(ask("00ff80")).toBe(false);
        expect(ask([0, 255, 128])).toBe(false);
        expect(ask(BYTES.buffer)).toBe(false);
        expect(ask(undefined)).toBe(false);
    });
});
