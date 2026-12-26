// WHO GETS A HOST AT THE SUPERVISOR'S FRAME, BY WHAT THE BROWSER HAS (frame.ts `makeHost`, the one place where a host
// comes to act for anybody; ./one-host.ts; gofractally/psibase#3352):
//   - a browser WITHOUT SharedWorker: a guest's host runs in the frame and the guest reads; an account gets NO host,
//     its page is told why, and no plugin is started or asked anything for it;
//   - a browser that HAS the worker and WILL NOT MAKE ONE: the same, with the words for that;
//   - `?host=frame`: a host in the frame for anybody, as the suites ask for it;
//   - a browser with the worker: the host is the worker.
// The host is a stand-in that records (as in frame-live.test.ts); the browser's worker and locks are stood in too, and
// who an app is entered as is what a test says (as in frame-take-up.test.ts). The rules alone: one-host.test.ts.
import { CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

/** Every host made IN THE FRAME: whom it was started for, and what reached it. */
const inFrame = vi.hoisted(() => ({ made: [] as { user: string; lives: number[]; calls: string[] }[] }));
vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        seen: { user: string; lives: number[]; calls: string[] };
        constructor(given: { user: string }) {
            this.seen = { user: given.user, lives: [], calls: [] };
            inFrame.made.push(this.seen);
        }
        attach() {}
        detach() {}
        live(_channel: unknown, id: number) {
            this.seen.lives.push(id);
        }
        liveStop() {}
        call(_channel: unknown, _id: number, method: string) {
            this.seen.calls.push(method);
        }
        notBelow() {}
        end() {}
    },
}));
// WHO EACH APP IS ENTERED AS is the key store's record: here what a test says of the app, and nobody otherwise.
const sealed = new Map<string, string>();
vi.mock("./session-reader", async (original) => ({
    ...(await original<typeof import("./session-reader")>()),
    readSession: async (app: string) => ({ ok: true, session: { user: sealed.get(app) ?? null, accounts: [] }, names: undefined }),
}));

const NETWORK = "net.example:8443";
const NO_WORKER = "This browser cannot keep your open tabs in step. Update your browser. If this page opened inside another app, open it in your browser instead.";
const NO_WORKER_HERE = "This browser cannot keep your open tabs in step in this window. Try a window that is not private, or another browser.";

/** Waits until `there()`: a page's first entry loads the host's code, which is more than a turn. Ends by itself where it never is. */
const until = async (there: () => boolean) => {
    for (let i = 0; i < 400 && !there(); ++i) await new Promise((turn) => setTimeout(turn, 5));
};

/** The workers this browser was ASKED to make, by name; and, of those it made, what the frame posted to each. */
const workers = { asked: [] as string[], made: [] as { name: string; posted: { t?: string; user?: string }[] }[] };
/** The accounts whose token the frame read from the key store: a host that starts for an account asks for it, and nothing else does here. */
const tokens: string[] = [];
/**
 * The browser the frame runs in: `none` has no SharedWorker (and has the locks, as the browsers this is about do);
 * `refuses` has it and throws when one is made; `current` makes it. `lock`: what asking for a lock does.
 */
const browser = (worker: "none" | "refuses" | "current", lock: (held: () => Promise<void>) => Promise<void> = (held) => held()) => {
    vi.stubGlobal(
        "SharedWorker",
        worker === "none"
            ? undefined
            : class {
                  port: object;
                  constructor(_url: string, options: { name: string }) {
                      workers.asked.push(options.name);
                      if (worker === "refuses") throw new DOMException("Access to shared workers is denied to origin", "SecurityError");
                      const made = { name: options.name, posted: [] as { t?: string; user?: string }[] };
                      workers.made.push(made);
                      this.port = { start() {}, close() {}, addEventListener() {}, postMessage: (message: { t?: string; user?: string }) => void made.posted.push(message) };
                  }
              },
    );
    Object.defineProperty(navigator, "locks", { configurable: true, value: { request: (_name: string, held: () => Promise<void>) => lock(held) } });
};

let create: (typeof import("./frame"))["createClientPluginHost"];
beforeAll(async () => {
    const dom = window as unknown as { happyDOM: { setURL(url: string): void } };
    dom.happyDOM.setURL(`https://supervisor.${NETWORK}/host.html`);
    // (This document's origin, as a browser has it: the frame reads the network from it.)
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    ({ createClientPluginHost: create } = await import("./frame"));
    for (const line of ["debug", "warn", "error"] as const) vi.spyOn(console, line).mockImplementation(() => undefined);
});
afterEach(() => {
    vi.unstubAllGlobals();
    Reflect.deleteProperty(navigator, "locks");
    sealed.clear();
    tokens.length = 0;
    inFrame.made.length = 0;
    workers.asked.length = 0;
    workers.made.length = 0;
    window.localStorage.clear();
});

/** A page of `app` opens its channel at the supervisor's frame, loaded at `/host.html` + `search` in the browser as it stands. */
const open = (app: string, search = "") => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html${search}`);
    const frame = create(
        {
            // (The key store has the app entered as whoever asks, with a token: a host that is started for an account gets one.)
            identity: async (_origin: string, user: string) => (tokens.push(user), { user, token: `a token of ${user}` }),
            submit: async () => ({ block: 0, floor: 0 }),
        },
        Promise.resolve("c0ffee"),
    );
    const got: { kind?: string; state?: unknown }[] = [];
    const page = { postMessage: (message: { payload: { kind?: string } }) => void got.push(message.payload) } as unknown as Window;
    const post = (more: object) => frame.handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel: "c", ...more }, origin: `https://${app}.${NETWORK}`, source: page } as unknown as MessageEvent);
    post({ action: "open" });
    return {
        post,
        /** What the page was told of its host's state. */
        told: () => got.filter((payload) => payload.kind === "state").map((payload) => payload.state),
        replies: () => got.filter((payload) => payload.kind === "reply"),
    };
};
/** The state a page is told where its host could not start. */
const notStarted = (app: string, why: string) => ({ status: "stale", reason: `the host could not start: ${why}`, user: "", service: app, session: 0 });
const QUERY = new Uint8Array([1, 2, 3]);

describe("a browser WITHOUT SharedWorker, at the supervisor's frame", () => {
    it("AN ACCOUNT IS REFUSED: its page is told that the host could not start, in the words for it; what the page asks then is answered by the frame; no host was made, so no plugin was started or asked anything for the account", async () => {
        browser("none");
        sealed.set("chat", "alice");
        const page = open("chat");
        await until(() => page.told().length > 0);
        expect(page.told()).toEqual([notStarted("chat", NO_WORKER)]);
        page.post({ action: "call", id: 1, method: "send", args: "[]" });
        await until(() => page.replies().length > 0);
        expect(page.replies()).toEqual([{ kind: "reply", id: 1, ok: false, source: "host", code: "unavailable", message: "the host could not start" }]);
        // (Nor was the account's token read from the key store: nothing was begun for it.)
        expect({ hosts: inFrame.made, tokens }).toEqual({ hosts: [], tokens: [] });
    });

    it("A GUEST GETS A HOST AND READS: nobody's host runs in the tab's own frame, the page's query reaches it, and the page is told of no failure", async () => {
        browser("none");
        const page = open("chat");
        page.post({ action: "live", id: 7, query: QUERY });
        await until(() => inFrame.made.some((host) => host.lives.length > 0));
        expect({ hosts: inFrame.made, told: page.told() }).toEqual({ hosts: [{ user: "", lives: [7], calls: [] }], told: [] });
    });

    it("`?host=frame` STILL MAKES ONE, for an account too: the suites' way", async () => {
        browser("none");
        sealed.set("chat", "alice");
        const page = open("chat", "?host=frame");
        page.post({ action: "call", id: 4, method: "read", args: "[]" });
        await until(() => inFrame.made.some((host) => host.calls.length > 0));
        expect({ hosts: inFrame.made, told: page.told() }).toEqual({ hosts: [{ user: "alice", lives: [], calls: ["read"] }], told: [] });
    });
});

describe("a browser that HAS SharedWorker and WILL NOT MAKE ONE (the catch), at the supervisor's frame", () => {
    it("AN ACCOUNT IS REFUSED WITH THE WORDS FOR THAT: the worker was asked for once, by the account's name; no host was made in the frame", async () => {
        browser("refuses");
        sealed.set("chat", "alice");
        const page = open("chat");
        await until(() => page.told().length > 0);
        expect({ told: page.told(), asked: workers.asked }).toEqual({ told: [notStarted("chat", NO_WORKER_HERE)], asked: ["psibase-client-host:c0ffee:alice"] });
        expect({ hosts: inFrame.made, tokens }).toEqual({ hosts: [], tokens: [] });
    });

    it("A GUEST's host runs in the frame, as before, and the guest reads", async () => {
        browser("refuses");
        const page = open("chat");
        page.post({ action: "live", id: 3, query: QUERY });
        await until(() => inFrame.made.some((host) => host.lives.length > 0));
        expect({ hosts: inFrame.made, told: page.told() }).toEqual({ hosts: [{ user: "", lives: [3], calls: [] }], told: [] });
    });
});

describe("a browser with SharedWorker, at the supervisor's frame", () => {
    it("AN ACCOUNT's host is the worker named for it, greeted as the account; none is made in the frame and the page is told of no failure", async () => {
        browser("current");
        sealed.set("chat", "alice");
        const page = open("chat");
        await until(() => workers.made.some((worker) => worker.posted.length > 0));
        expect({ workers: workers.made.map((worker) => ({ name: worker.name, first: worker.posted[0]?.t, user: worker.posted[0]?.user })), hosts: inFrame.made, told: page.told() }).toEqual({
            workers: [{ name: "psibase-client-host:c0ffee:alice", first: "hello", user: "alice" }],
            hosts: [],
            told: [],
        });
    });

    it("AN ACCOUNT WHOSE SHARED HOST FAILS FOR ANOTHER REASON THAN THE WORKER (here: the lock) gets no host in the frame either, and its page is told THAT failure, not that the browser will not share", async () => {
        browser("current", () => {
            throw new Error("the lock was not given");
        });
        sealed.set("chat", "alice");
        const page = open("chat");
        await until(() => page.told().length > 0);
        expect({ told: page.told(), hosts: inFrame.made }).toEqual({ told: [notStarted("chat", "the lock was not given")], hosts: [] });
    });

    it("`?host=frame` is a host in the frame there too, and no worker is asked for", async () => {
        browser("current");
        sealed.set("chat", "alice");
        const page = open("chat", "?host=frame");
        page.post({ action: "call", id: 5, method: "read", args: "[]" });
        await until(() => inFrame.made.some((host) => host.calls.length > 0));
        expect({ hosts: inFrame.made, asked: workers.asked }).toEqual({ hosts: [{ user: "alice", lives: [], calls: ["read"] }], asked: [] });
    });
});
