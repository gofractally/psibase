// WHEN THE SUPERVISOR'S FRAME SAYS `bye` TO A SHARED HOST IT LETS GO (frame.ts `shared`, gofractally/psibase#3205):
// when its document stays in use (the last page it had on that account closed), and NEVER once its own document was
// left (`pagehide`: the browser may keep the document, and the page's library closes its channels in a kept document
// only when it is shown again). The host's end is the real one (remote.ts `serveHost`), behind a stand-in for the
// shared worker and for the browser's locks: it is told to end only where the frame said `bye`.
import { CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import type { ClientHost } from "./host";
import { type FromHost, type ToHost, serveHost } from "./remote";

vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));

const NETWORK = "net.example:8443";
const turns = () => new Promise((r) => setTimeout(r, 5));
const until = async (there: () => boolean) => {
    for (let i = 0; i < 400 && !there(); ++i) await turns();
};

/** The browser's locks, as far as they go here: one holder of a name at a time, the next when the holder's work is done. */
const locks = (() => {
    const tails = new Map<string, Promise<unknown>>();
    return {
        request: (name: string, work: () => unknown) => {
            const mine = (tails.get(name) ?? Promise.resolve()).then(() => work());
            tails.set(name, mine.catch(() => undefined));
            return mine;
        },
    };
})();

/** One shared worker for each name, each with the real host's end: what it heard, how often it was told to end. */
type Worker = { heard: ToHost[]; made: number; ended: number; empty: number; connect: ReturnType<typeof serveHost> };
const workers = new Map<string, Worker>();
const workerOf = (name: string): Worker => {
    let worker = workers.get(name);
    if (worker) return worker;
    const mine: Worker = {
        heard: [],
        made: 0,
        ended: 0,
        empty: 0,
        connect: serveHost(
            async () => {
                mine.made += 1;
                return { attach: () => undefined, detach: () => undefined, notBelow: () => undefined, renewed: () => undefined, end: () => void (mine.ended += 1), settled: () => Promise.resolve() } as unknown as ClientHost;
            },
            (lock, run) => void locks.request(lock, async () => run()),
            undefined,
            undefined,
            () => void (mine.empty += 1),
        ),
    };
    workers.set(name, (worker = mine));
    return worker;
};
class StandInSharedWorker {
    port: { start(): void; postMessage(message: ToHost): void; addEventListener(type: string, listener: (event: { data: FromHost }) => void): void; close(): void };
    constructor(_url: string, options: { name: string }) {
        const worker = workerOf(options.name);
        const listeners: ((event: { data: FromHost }) => void)[] = [];
        let toHost: ((message: ToHost) => void) | undefined;
        let closed = false;
        this.port = {
            start: () => undefined,
            // (What was posted before the port was closed still arrives, as with a real port.)
            postMessage: (message) => {
                if (closed) return;
                worker.heard.push(message);
                queueMicrotask(() => toHost?.(message));
            },
            addEventListener: (_type, listener) => void listeners.push(listener),
            close: () => void (closed = true),
        };
        worker.connect({
            post: (message) => queueMicrotask(() => !closed && listeners.forEach((listener) => listener({ data: message }))),
            onMessage: (handler) => void (toHost = handler),
        });
    }
}

let handle: (event: MessageEvent) => void;
let create: (typeof import("./frame"))["createClientPluginHost"];
beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    Object.defineProperty(navigator, "locks", { configurable: true, value: locks });
    (globalThis as unknown as { SharedWorker: unknown }).SharedWorker = StandInSharedWorker;
    // (The frame's module is loaded here, once, as the other frame tests load it: a test's own time is the test's.)
    ({ createClientPluginHost: create } = await import("./frame"));
});
afterEach(() => workers.clear());

/** A frame of its own for each case (what it knows of its document being left is the frame's, and stays). */
const frame = () => {
    handle = create({ identity: async () => ({ user: undefined, token: undefined }), submit: async () => ({ block: 0, floor: 0 }), signOut: async () => true }, Promise.resolve("c0ffee")).handle;
};
const page = { postMessage: () => undefined } as unknown as Window;
const origin = `https://chat.${NETWORK}`;
const post = (action: string) => handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel: "c", action }, origin, source: page } as unknown as MessageEvent);
const only = () => {
    expect([...workers.keys()]).toHaveLength(1);
    return [...workers.values()][0];
};
const byes = (worker: Worker) => worker.heard.filter((m) => m.t === "bye").length;

describe("the frame's `bye` to a shared host it lets go", () => {
    it("IS SAID when its last page on that account closes and its document stays in use: the worker is told to end", async () => {
        frame();
        post("open");
        await until(() => workers.size === 1 && only().made === 1);
        expect([only().made, byes(only()), only().empty]).toEqual([1, 0, 0]);
        post("close");
        await until(() => only().empty > 0);
        expect([byes(only()), only().ended, only().empty]).toEqual([1, 1, 1]);
        // (Nothing is said on the port after it: the word is the frame's last.)
        expect(only().heard.at(-1)).toEqual({ t: "bye" });
    });

    it("IS NOT SAID once the frame's own document was left (`pagehide`): its lock is freed, the host ends, the worker is NOT told to end", async () => {
        frame();
        post("open");
        await until(() => workers.size === 1 && only().made === 1);
        window.dispatchEvent(new Event("pagehide"));
        post("close");
        await until(() => only().ended > 0);
        await turns();
        expect([byes(only()), only().ended, only().empty]).toEqual([0, 1, 0]);
    });
});
