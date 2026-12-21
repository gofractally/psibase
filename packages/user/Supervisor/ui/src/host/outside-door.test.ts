// @vitest-environment node
// THE TWO FRAMES OF AN OUTSIDE REQUEST, END TO END (gofractally/psibase#2456): the `/host.html` frame's door
// (outside-client.ts `outsideDoor`) and what its child `/outside.html` runs (outside.ts `serveOutside`), the real
// code of both, put together over two windows that this file makes.
//
// WHY THE WINDOWS ARE MADE TWICE. A window is told by the browser which window a message came from
// (`event.source`), and one engine was seen to tell it wrongly: in Playwright's WebKit 27.2 a message that a
// frame posts to a window of ITS OWN ORIGIN from a promise's reaction or a timer, by a call that stands in tail
// position of strict code all the way down, arrives with THE RECEIVING WINDOW ITSELF as its source (a message
// posted while the frame's script first runs has the right one, and so has a message on a port, which has no
// source at all). That was this path's fault there: the child's answer came to the door as if the door's own
// window had sent it, and was not taken. So each rule is held over windows that report a source as it should be,
// and over windows that report every later message between them as WebKit did at its worst. What the engine
// itself does is not shown here: Home's node walk shows it (packages/user/Home/ui/e2e/outside-hosts-node.mjs,
// steps 5 and 10, run in both engines).
import { afterEach, describe, expect, it } from "vitest";

import { type OutsideEnv, type OutsideRequest, serveOutside } from "./outside";
import { type OutsideWindow, outsideDoor } from "./outside-client";
import { memoryOutside } from "./outside-store";

const ORIGIN = "https://supervisor.net.example";
const who = { chain: "c0ffee", user: "alice", app: "bridge", via: "bridge" };
const get = (path: string, host = "chain-a.example"): OutsideRequest => ({ host, method: "GET", path, contentType: "", body: new Uint8Array() });
const turns = () => new Promise((r) => setTimeout(r, 10));

/** How the windows report where a message came from. */
const ENGINES = ["as it should be", "as Playwright's WebKit 27.2 was seen to, at its worst"] as const;
type Engine = (typeof ENGINES)[number];
type Listener = (event: MessageEvent) => void;
type Posted = { message: unknown; targetOrigin: string; transfer: Transferable[] };

const ends: (() => void)[] = [];
afterEach(() => {
    for (const end of ends.splice(0)) end();
});

/**
 * A parent window and its one framed child, as far as the door and the child's script use a window. The child's
 * document "loads" (its script runs: `serveOutside`) when the door puts its frame into the parent's document.
 * A message is cloned, is delivered in a turn of its own, and reaches only a window of the origin it was posted for,
 * as a browser does it.
 */
const windows = (engine: Engine, { loads = true }: { loads?: boolean } = {}) => {
    const store = memoryOutside();
    const listeners: { parent: Listener[]; child: Listener[] } = { parent: [], child: [] };
    const timers: { run(): void; ms: number; on: boolean }[] = [];
    const fetched: string[] = [];
    /** What the outside host answers, by path: its words, or a wait the test ends. */
    const held = new Map<string, () => void>();
    const env: OutsideEnv = {
        fetch: (async (url: string) => {
            fetched.push(url);
            const path = new URL(url).pathname;
            if (path.startsWith("/held")) await new Promise<void>((go) => held.set(path, go));
            return new Response(`the outside host's words for ${path}`, { status: 200, headers: { "Content-Type": "text/plain" } });
        }) as unknown as typeof fetch,
        setTimeout: () => 0,
        clearTimeout: () => undefined,
    };
    /** The child's script is running for the first time. */
    let firstRun = false;
    const deliver = (to: "parent" | "child", from: object, fromOrigin: string, { message, targetOrigin, transfer }: Posted) => {
        if (targetOrigin !== "*" && targetOrigin !== ORIGIN) return;
        const receiver = to === "parent" ? parent : child;
        const source = engine === "as it should be" || firstRun ? from : receiver;
        for (const port of transfer) ends.push(() => (port as MessagePort).close());
        const event = { data: structuredClone(message), origin: fromOrigin, source, ports: transfer } as unknown as MessageEvent;
        setTimeout(() => listeners[to].forEach((listener) => listener(event)), 0);
    };
    const frame = { hidden: false, src: "", contentWindow: null as unknown, removed: false, setAttribute: () => undefined, remove: () => void (frame.removed = true) };
    const parent = {
        document: {
            createElement: () => frame,
            body: {
                appendChild: (made: typeof frame) => {
                    made.contentWindow = child;
                    if (!loads) return made;
                    setTimeout(() => {
                        firstRun = true;
                        serveOutside(child as never, store.has, env);
                        firstRun = false;
                    }, 0);
                    return made;
                },
            },
        },
        location: { origin: ORIGIN },
        addEventListener: (_type: "message", listener: Listener) => void listeners.parent.push(listener),
        setTimeout: (run: () => void, ms: number) => timers[timers.push({ run, ms, on: true }) - 1],
        clearTimeout: (handle: unknown) => void ((handle as { on: boolean }).on = false),
        postMessage: (message: unknown, targetOrigin: string, transfer: Transferable[] = []) => deliver("parent", child, ORIGIN, { message, targetOrigin, transfer }),
    };
    const child = {
        parent: parent as object,
        location: { origin: ORIGIN },
        addEventListener: (_type: "message", listener: Listener) => void listeners.child.push(listener),
        postMessage: (message: unknown, targetOrigin: string, transfer: Transferable[] = []) => deliver("child", parent, ORIGIN, { message, targetOrigin, transfer }),
    };
    /** The door's clock: every wait of that length that is still running ends now. */
    const after = (ms: number) => timers.filter((timer) => timer.on && timer.ms === ms).forEach((timer) => ((timer.on = false), timer.run()));
    /** A message to the parent's window from `from`, as the browser would hand it over (the test's own: a window that is not the child, or the child under another origin). */
    const tellParent = (from: object, fromOrigin: string, message: unknown, transfer: Transferable[] = []) => deliver("parent", from, fromOrigin, { message, targetOrigin: "*", transfer });
    return { door: outsideDoor(parent as unknown as OutsideWindow), store, fetched, held, frame, child, after, tellParent };
};
/** A channel whose ports are closed when the test ends. */
const channel = () => {
    const made = new MessageChannel();
    ends.push(() => (made.port1.close(), made.port2.close()));
    return made;
};
const text = (body: Uint8Array) => new TextDecoder().decode(body);
const READY_MS = 10_000;
const ANSWER_MS = 25_000;

describe.each(ENGINES)("an outside request through the frame's door, where a message's source is reported %s", (engine) => {
    it("is made by the child for a host on the user's list, and the outside host's answer comes back", async () => {
        const w = windows(engine);
        await w.store.set(who.chain, who.user, who.app, who.via, "chain-a.example", true);
        const asked = w.door(get("/proof"), who);
        let late = "";
        // (Where the answer is lost the door gives up by its own clock; the test does not wait for that.)
        void turns().then(turns).then(turns).then(() => ((late = "the door was still waiting after the child had answered"), w.after(READY_MS), w.after(ANSWER_MS)));
        const answer = await asked.catch((e: Error) => e.message);
        expect(late).toBe("");
        expect(answer).toEqual({ status: 200, contentType: "text/plain", body: expect.any(Uint8Array) });
        expect(text((answer as { body: Uint8Array }).body)).toBe("the outside host's words for /proof");
        expect(w.fetched).toEqual(["https://chain-a.example/proof"]);
        expect(w.frame.src).toBe("/outside.html");
    });

    it("is refused by the child itself for a host that is not on the list, and the door hands on the child's own words", async () => {
        const w = windows(engine);
        await w.store.set(who.chain, who.user, who.app, who.via, "chain-a.example", true);
        const asked = w.door(get("/proof", "chain-b.example"), who);
        void turns().then(turns).then(turns).then(() => (w.after(READY_MS), w.after(ANSWER_MS)));
        await expect(asked).rejects.toThrow(/^not-allowed: bridge may not contact chain-b\.example: it is not on your list of outside hosts$/);
        expect(w.fetched).toEqual([]);
    });

    it("gives each of two requests its own answer, whichever the outside host answers first", async () => {
        const w = windows(engine);
        await w.store.set(who.chain, who.user, who.app, who.via, "chain-a.example", true);
        const [first, second] = [w.door(get("/held/1"), who), w.door(get("/held/2"), who)];
        const got: string[] = [];
        void first.then((a) => got.push(`the first was given: ${text(a.body)}`), (e: Error) => got.push(`the first: ${e.message}`));
        void second.then((a) => got.push(`the second was given: ${text(a.body)}`), (e: Error) => got.push(`the second: ${e.message}`));
        await turns().then(turns);
        expect([...w.held.keys()].sort()).toEqual(["/held/1", "/held/2"]);
        w.held.get("/held/2")?.();
        await turns().then(turns);
        expect(got).toEqual(["the second was given: the outside host's words for /held/2"]);
        w.held.get("/held/1")?.();
        await turns().then(turns);
        expect(got).toEqual(["the second was given: the outside host's words for /held/2", "the first was given: the outside host's words for /held/1"]);
    });
});

describe("who the door and the child take for each other", () => {
    it("the door asks only its own child of its own origin: a window that is not the child, and the child's window under another origin, are handed no request", async () => {
        const w = windows("as it should be", { loads: false });
        await w.store.set(who.chain, who.user, who.app, who.via, "chain-a.example", true);
        const asked = w.door(get("/proof"), who);
        const got: unknown[] = [];
        const hear = (port: MessagePort) => (port.onmessage = (event) => void got.push(event.data));
        const [stranger, moved] = [channel(), channel()];
        hear(stranger.port1);
        hear(moved.port1);
        // A window that is not the door's child says it is ready, in the child's words, and hands over a port; so does the child's window from another origin.
        w.tellParent({}, ORIGIN, { psibaseOutside: 1, ready: true }, [stranger.port2]);
        w.tellParent(w.child, "https://elsewhere.example", { psibaseOutside: 1, ready: true }, [moved.port2]);
        await turns().then(turns);
        expect(got).toEqual([]);
        expect(w.fetched).toEqual([]);
        w.after(READY_MS);
        await expect(asked).rejects.toThrow(/^host: the supervisor's page for outside requests did not load$/);
        expect(w.frame.removed).toBe(true);
    });

    it("the child hands its one port to its parent's window for its own origin only, and to nobody where it is not framed", () => {
        const posted: Posted[] = [];
        const post = (message: unknown, targetOrigin: string, transfer: Transferable[] = []) => {
            for (const port of transfer) ends.push(() => (port as MessagePort).close());
            posted.push({ message, targetOrigin, transfer });
        };
        const framed = { parent: { postMessage: post }, location: { origin: ORIGIN } };
        serveOutside(framed as never, async () => true);
        expect(posted).toEqual([{ message: { psibaseOutside: 1, ready: true }, targetOrigin: ORIGIN, transfer: [expect.anything()] }]);

        const alone: { parent?: object; location: { origin: string }; postMessage: typeof post } = { location: { origin: ORIGIN }, postMessage: post };
        alone.parent = alone;
        serveOutside(alone as never, async () => true);
        expect(posted).toHaveLength(1);
    });
});
