// THE WINDOW COMES TO THE FRONT (frame.ts, `visibilitychange`): the frame says so to the host its pages are on,
// once, for one of them. Nothing is said when the window is hidden. What the host does with it (a moment at which a
// node that had no place is asked again, under the floor): host-no-place.test.ts; which pages are named where the
// frame is on several hosts: host-set.test.ts (`onePageEach`).
// (The host here is a stand-in that records.)
import { CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { beforeAll, describe, expect, it, vi } from "vitest";

import type { Channel } from "./host";

const hosts = vi.hoisted(() => ({ made: [] as { attached: unknown[]; fronts: unknown[] }[] }));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        seen = { attached: [] as Channel[], fronts: [] as Channel[] };
        constructor() {
            hosts.made.push(this.seen);
        }
        attach(channel: Channel) {
            this.seen.attached.push(channel);
        }
        detach() {}
        pageFront(channel: Channel) {
            this.seen.fronts.push(channel);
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
const pageWindow = () => ({ postMessage: () => undefined }) as unknown as Window;

let handle: (event: MessageEvent) => void;
beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    // (This document's origin, as a browser has it: the frame reads the network from it.)
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    const { createClientPluginHost } = await import("./frame");
    handle = createClientPluginHost({ identity: async () => ({ user: undefined, token: undefined }), submit: async () => ({ block: 0, floor: 0 }) }, Promise.resolve("c0ffee")).handle;
});

/** A message from the page at `app`'s origin, on its channel `c`. */
const from = (app: string, source: Window, more: object) => handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel: "c", ...more }, origin: `https://${app}.${NETWORK}`, source } as unknown as MessageEvent);
/** The window that holds this frame becomes `state`, as the document says it. */
const becomes = (state: "visible" | "hidden") => {
    Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
    document.dispatchEvent(new Event("visibilitychange"));
};
const fronts = () => hosts.made.flatMap((host) => host.fronts) as Channel[];

describe("the window comes to the front (frame.ts)", () => {
    it("the host is told ONCE, for one of the frame's pages on it, when the document becomes visible; not when it becomes hidden, and not for a page that is on no host yet", async () => {
        const [shop, board] = [pageWindow(), pageWindow()];
        from("shop", shop, { action: "open" });
        // (Opened, and not entered on a host yet: nobody's moment.)
        becomes("visible");
        from("board", board, { action: "open" });
        await until(() => hosts.made.flatMap((host) => host.attached).length === 2);
        becomes("hidden");
        await turns();
        expect(fronts()).toEqual([]);
        becomes("visible");
        await turns();
        expect(fronts()).toHaveLength(1);
        expect(hosts.made[0].attached).toContain(fronts()[0]);
        // Each time it comes to the front, once more.
        becomes("hidden");
        becomes("visible");
        await turns();
        expect(fronts()).toHaveLength(2);
    });
});
