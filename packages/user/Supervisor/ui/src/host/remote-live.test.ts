// @vitest-environment node
// A PAGE'S LIVE QUERY BETWEEN A FRAME AND THE HOST ITS USER'S TABS SHARE (remote.ts): the query goes to the host
// and every answer comes back as BYTES, through ports that copy as a MessagePort does (the structured clone).
import { describe, expect, it } from "vitest";

import type { Channel, ClientHost, Payload } from "./host";
import { type FromHost, type Port, type ToHost, remoteHost, serveHost, transferOf } from "./remote";
import { channelOf } from "../test/named";

/** Two ends that deliver to each other as ports do: a copy of the message (what cannot be copied throws), a turn later, in order. */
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
const BYTES = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28, 0xfe]);

const setup = () => {
    const opened: { channel: Channel; id: number; query: Uint8Array }[] = [];
    const stopped: { channel: Channel; id: number }[] = [];
    const detached: Channel[] = [];
    const fronts: Channel[] = [];
    const gone = new Map<string, () => void>();
    const connect = serveHost(
        async () =>
            ({
                attach: () => undefined,
                detach: (c: Channel) => void detached.push(c),
                live: (channel: Channel, id: number, query: Uint8Array) => void opened.push({ channel, id, query }),
                liveStop: (channel: Channel, id: number) => void stopped.push({ channel, id }),
                pageFront: (channel: Channel) => void fronts.push(channel),
                notBelow: () => undefined,
                end: () => undefined,
            }) as unknown as ClientHost,
        (lock, run) => void gone.set(lock, run),
    );
    const ports = pair();
    connect(ports.host);
    const frame = remoteHost(ports.frame, { t: "hello", user: "alice", token: "t", chain: "c", siblingTemplate: "https://x-app-placeholder.example/", lock: "L" }, async () => ({}), async () => "t", () => undefined);
    const got: Payload[] = [];
    const page: Channel = channelOf({ app: "board", send: (payload) => void got.push(payload) });
    frame.attach(page);
    return { frame, page, got, opened, stopped, detached, fronts, gone, crossed: ports.crossed, toHost: ports.frame };
};

describe("a page's live query between a frame and the shared host (remote.ts)", () => {
    it("the query reaches the host as the bytes the page gave, on the page's channel; a stop follows it; neither is text on the way", async () => {
        const s = setup();
        s.frame.live(s.page, 3, BYTES);
        s.frame.liveStop(s.page, 3);
        await turns();
        expect(s.opened).toHaveLength(1);
        expect(s.opened[0].channel.app).toBe("board");
        expect(s.opened[0].id).toBe(3);
        expect(s.opened[0].query).toBeInstanceOf(Uint8Array);
        expect([...s.opened[0].query]).toEqual([...BYTES]);
        expect(s.stopped).toEqual([{ channel: s.opened[0].channel, id: 3 }]);
        // As it crossed: a `Uint8Array` in the message, and no text that holds it.
        const sent = s.crossed.toHost.find((m) => m.t === "live") as Extract<ToHost, { t: "live" }>;
        expect(sent.query).toBeInstanceOf(Uint8Array);
        expect(Object.values(sent).filter((v) => typeof v === "string")).toEqual(["live", sent.ch]);
    });

    it("an answer reaches the page as the bytes the host sent, handed over and not copied; its end comes with the words", async () => {
        const s = setup();
        s.frame.live(s.page, 3, BYTES);
        await turns();
        const answer = new Uint8Array([7, 0xff, 0, 0x80]);
        s.opened[0].channel.send({ kind: "live", id: 3, block: 9, pending: true, followed: false, answer });
        s.opened[0].channel.send({ kind: "live-end", id: 3, message: "the plugin stopped" });
        await turns();
        expect(s.got).toHaveLength(2);
        const item = s.got[0] as Extract<Payload, { kind: "live" }>;
        expect(item.answer).toBeInstanceOf(Uint8Array);
        expect(item).toEqual({ kind: "live", id: 3, block: 9, pending: true, followed: false, answer: new Uint8Array([7, 0xff, 0, 0x80]) });
        expect(s.got[1]).toEqual({ kind: "live-end", id: 3, message: "the plugin stopped" });
        // (Handed over: the host's own array is empty after, as a transferred buffer's is.)
        expect(s.crossed.handedOver).toBe(1);
        expect(answer.byteLength).toBe(0);
    });

    it("when the frame is gone its pages are detached at the host (which stops their live queries: host.ts `detach`)", async () => {
        const s = setup();
        s.frame.live(s.page, 3, BYTES);
        await turns();
        s.gone.get("L")!();
        await turns();
        expect(s.detached).toEqual([s.opened[0].channel]);
    });

    it("a live query asked of a host that could not be made is answered ended, in words; a stop is answered nothing", async () => {
        const ports = pair();
        const connect = serveHost(
            () => new Promise<ClientHost>((_, reject) => setTimeout(() => reject(new Error("no broker")), 20)),
            () => undefined,
        );
        connect(ports.host);
        const frame = remoteHost(ports.frame, { t: "hello", user: "alice", token: "t", chain: "c", siblingTemplate: "https://x-app-placeholder.example/", lock: "L" }, async () => ({}), async () => "t", () => undefined);
        const got: Payload[] = [];
        const page: Channel = channelOf({ app: "board", send: (payload) => void got.push(payload) });
        frame.attach(page);
        frame.live(page, 3, BYTES);
        frame.liveStop(page, 4);
        await new Promise((r) => setTimeout(r, 60));
        expect(got.filter((p) => p.kind === "live-end")).toEqual([{ kind: "live-end", id: 3, message: "the host could not start: no broker" }]);
    });
});

describe("a page's window that came to the front, between a frame and the shared host (remote.ts)", () => {
    it("is said to the host for the frame's page, with nothing but the page's channel; for a channel the frame does not have, nothing is said and nothing is heard", async () => {
        const s = setup();
        s.frame.live(s.page, 3, BYTES);
        s.frame.pageFront(s.page);
        // (A channel this frame never attached is not named to the host at all.)
        s.frame.pageFront(channelOf({ app: "board", send: () => undefined }));
        await turns();
        expect(s.crossed.toHost.filter((m) => m.t === "front")).toEqual([{ t: "front", ch: (s.crossed.toHost.find((m) => m.t === "attach") as { ch: string }).ch }]);
        expect(s.fronts).toEqual([s.opened[0].channel]);
        // And a name the host does not know for this frame (another frame's page, or one that closed) is nobody's.
        s.toHost.post({ t: "front", ch: "not-a-channel" });
        await turns();
        expect(s.fronts).toHaveLength(1);
    });
});
