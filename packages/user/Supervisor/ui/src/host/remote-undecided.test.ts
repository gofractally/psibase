// @vitest-environment node
// THE DOCK'S WORD THAT A QUESTION ENDED WITH NOTHING DECIDED, BETWEEN A FRAME AND THE HOST ITS USER'S TABS SHARE
// (remote.ts): it reaches the host on the page's own channel, with HOW it ended, through ports that copy as a
// MessagePort does.
import { describe, expect, it } from "vitest";

import type { Channel, ClientHost } from "./host";
import { type FromHost, type Port, type ToHost, remoteHost, serveHost } from "./remote";

const ID = "0123456789abcdef0123456789abcdef";
const turns = () => new Promise((r) => setTimeout(r, 5));

const setup = () => {
    let toHost: ((m: ToHost) => void) | undefined;
    let toFrame: ((m: FromHost) => void) | undefined;
    const crossed: ToHost[] = [];
    const hostEnd: Port<ToHost, FromHost> = { post: (m) => void Promise.resolve().then(() => toFrame?.(structuredClone(m))), onMessage: (h) => (toHost = h) };
    const frameEnd: Port<FromHost, ToHost> = {
        post: (m) => {
            const copy = structuredClone(m);
            crossed.push(copy);
            void Promise.resolve().then(() => toHost?.(copy));
        },
        onMessage: (h) => (toFrame = h),
    };
    const attached: Channel[] = [];
    const said: { channel: Channel; app: string; request: string; how: unknown }[] = [];
    const connect = serveHost(
        async () =>
            ({
                attach: (c: Channel) => void attached.push(c),
                detach: () => undefined,
                undecided: (channel: Channel, app: string, request: string, how?: unknown) => void said.push({ channel, app, request, how }),
                notBelow: () => undefined,
                end: () => undefined,
            }) as unknown as ClientHost,
        () => undefined,
    );
    connect(hostEnd);
    const frame = remoteHost(frameEnd, { t: "hello", user: "alice", token: "t", chain: "c", siblingTemplate: "https://x-app-placeholder.example/", lock: "L" }, async () => ({ id: "" }), async () => "t", () => undefined);
    const page = (app: string): Channel => {
        const channel: Channel = { app, shell: "home", send: () => undefined };
        frame.attach(channel);
        return channel;
    };
    return { frame, page, attached, said, crossed };
};

describe("the dock's word that a question ended with nothing decided, between a frame and the shared host (remote.ts)", () => {
    it("reaches the host on the channel of the page it was said for, with the app, the request and HOW it ended", async () => {
        const s = setup();
        const shop = s.page("shop");
        const symbol = s.page("symbol");
        s.frame.undecided(shop, "tokens", ID, "blocked");
        s.frame.undecided(symbol, "tokens", ID, "cannot-show");
        s.frame.undecided(shop, "tokens", ID);
        await turns();
        expect(s.attached.map((c) => c.app)).toEqual(["shop", "symbol"]);
        expect(s.said).toEqual([
            { channel: s.attached[0], app: "tokens", request: ID, how: "blocked" },
            { channel: s.attached[1], app: "tokens", request: ID, how: "cannot-show" },
            { channel: s.attached[0], app: "tokens", request: ID, how: undefined },
        ]);
        // As it crossed: the page's name on this port, the two ids and the word, and nothing else.
        const sent = s.crossed.filter((m) => m.t === "undecided");
        expect(sent.map((m) => Object.keys(m).sort())).toEqual([["app", "ch", "how", "request", "t"], ["app", "ch", "how", "request", "t"], ["app", "ch", "request", "t"]]);
    });
});
