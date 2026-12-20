// THE DOCK'S WORD THAT A QUESTION ENDED WITH NOTHING DECIDED, AT THE SUPERVISOR'S FRAME (frame.ts `handle`): it
// is the dock's alone, taken on a channel this frame made as the dock's for an app's page (the ORIGIN that posted
// was the dock's), and it goes to the host with HOW it ended, one of four words. No other page's is taken.
// (The host here is a stand-in that records; the host itself: host-undecided.test.ts.)
import { CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { beforeAll, describe, expect, it, vi } from "vitest";

import type { Channel } from "./host";

type Said = { channel: Channel; app: string; request: string; how: unknown };
const hosts = vi.hoisted(() => ({ made: [] as { calls: unknown[]; said: unknown[] }[] }));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        seen = { calls: [] as { channel: Channel; id: number }[], said: [] as Said[] };
        constructor() {
            hosts.made.push(this.seen);
        }
        attach() {}
        detach() {}
        call(channel: Channel, id: number) {
            this.seen.calls.push({ channel, id });
        }
        undecided(channel: Channel, app: string, request: string, how?: unknown) {
            this.seen.said.push({ channel, app, request, how });
        }
        notBelow() {}
        end() {}
    },
}));

const NETWORK = "net.example:8443";
const ID = "0123456789abcdef0123456789abcdef";
const turns = () => new Promise((r) => setTimeout(r, 20));
const until = async (there: () => boolean) => {
    for (let i = 0; i < 250 && !there(); ++i) await turns();
};
const aWindow = () => ({ postMessage: () => undefined }) as unknown as Window;

let handle: (event: MessageEvent) => void;
beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    const { createClientPluginHost } = await import("./frame");
    handle = createClientPluginHost({ identity: async () => ({ user: undefined, token: undefined }), submit: async () => ({ block: 0, floor: 0 }) }, Promise.resolve("c0ffee")).handle;
});
const from = (app: string, source: Window, channel: string, more: object) => handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel, ...more }, origin: `https://${app}.${NETWORK}`, source } as unknown as MessageEvent);
const calls = () => hosts.made.flatMap((h) => h.calls) as { channel: Channel; id: number }[];
const said = () => hosts.made.flatMap((h) => h.said) as Said[];
/** The page on `channel` of `source` is opened and ON ITS HOST: a call of it has arrived there. */
const opened = async (app: string, source: Window, channel: string, id: number, open: object = {}) => {
    from(app, source, channel, { action: "open", ...open });
    await turns();
    from(app, source, channel, { action: "call", id, method: "get", args: "[]" });
    await until(() => calls().some((c) => c.id === id));
    return calls().find((c) => c.id === id)?.channel;
};

describe("the dock's word that a question ended with nothing decided, at the supervisor's frame (frame.ts)", () => {
    it("goes to the host on the channel of the page that asked, with HOW it ended; a word that is none of the four is no request at all", async () => {
        const dock = aWindow();
        const channel = await opened("home", dock, "shop:1:main", 11, { view: "shop" });
        expect([channel?.app, channel?.shell]).toEqual(["shop", "home"]);
        for (const how of ["closed", "busy", "blocked", "cannot-show"]) from("home", dock, "shop:1:main", { action: "undecided", app: "tokens", request: ID, how });
        from("home", dock, "shop:1:main", { action: "undecided", app: "tokens", request: ID, how: "declined" });
        from("home", dock, "shop:1:main", { action: "undecided", app: "tokens", request: ID });
        await turns();
        expect(said()).toEqual([
            { channel, app: "tokens", request: ID, how: "closed" },
            { channel, app: "tokens", request: ID, how: "busy" },
            { channel, app: "tokens", request: ID, how: "blocked" },
            { channel, app: "tokens", request: ID, how: "cannot-show" },
            { channel, app: "tokens", request: ID, how: undefined },
        ]);
    });

    it("is the dock's alone: a page of its own that says it, and the terminal page in the dock, are not heard", async () => {
        const before = said().length;
        const shop = aWindow();
        const own = await opened("shop", shop, "c", 21);
        expect([own?.app, own?.shell]).toEqual(["shop", undefined]);
        from("shop", shop, "c", { action: "undecided", app: "tokens", request: ID, how: "closed" });
        const dock = aWindow();
        const terminal = await opened("home", dock, "terminal:1", 22, { view: "shop", terminal: true });
        expect([terminal?.app, terminal?.shell, terminal?.terminal]).toEqual(["shop", "home", true]);
        from("home", dock, "terminal:1", { action: "undecided", app: "tokens", request: ID, how: "closed" });
        await turns();
        expect(said().slice(before)).toEqual([]);
    });
});
