// This page's side of the supervisor's frame (link.ts): what it posts, to
// whom, and whose messages it takes.
import { describe, expect, it } from "vitest";

import { type State, connect, rootHost, siblingUrl, waitsForDock } from "./link";

const HERE = { protocol: "https:", host: "cli.net.example:8443" };
const SUPERVISOR = "https://supervisor.net.example:8443";

/** A document and a window that hold one frame: what was posted to it, and a way to speak as it (or as somebody else). */
const page = () => {
    type Posted = Record<string, unknown> & { channel: string; id: number };
    const posted: { message: Posted; target: string }[] = [];
    const frame = { postMessage: (message: Posted, target: string) => void posted.push({ message, target }) };
    const element = { src: "", style: {} as Record<string, string>, contentWindow: frame };
    type Heard = { data: unknown; origin: string; source: unknown };
    const listeners: ((event: Heard) => void)[] = [];
    const doc = { createElement: () => element, body: { appendChild: () => undefined } } as unknown as Document;
    const win = { addEventListener: (_: string, fn: (event: Heard) => void) => void listeners.push(fn) } as unknown as Window;
    const hear = (data: unknown, origin = SUPERVISOR, source: unknown = frame) => listeners.forEach((fn) => fn({ data, origin, source }));
    return { doc, win, posted, element, hear, frame };
};
const ready = async () => {
    const p = page();
    const linked = connect(p.doc, p.win, HERE);
    p.hear({ type: "CLIENT_HOST_READY", protocol: 1 });
    return { ...p, link: await linked };
};

describe("an app's address", () => {
    it("is the app's name before this network's root, with the page's own scheme and port", () => {
        expect(rootHost("cli.net.example:8443")).toBe("net.example:8443");
        expect(siblingUrl("tokens", "/x", HERE)).toBe("https://tokens.net.example:8443/x");
    });
});

describe("the supervisor's frame", () => {
    it("is the host-only page of the supervisor's own origin, and every message is posted to that origin only", async () => {
        const p = await ready();
        expect(p.element.src).toBe(`${SUPERVISOR}/host.html`);
        const channel = p.link.open("tokens", {});
        channel.call(3, "figures", "{}");
        expect(p.posted.every((m) => m.target === SUPERVISOR)).toBe(true);
        const [open, call] = p.posted.map((m) => m.message);
        expect(open).toMatchObject({ type: "CLIENT_PLUGIN_REQUEST", action: "open", view: "tokens" });
        expect(call).toMatchObject({ type: "CLIENT_PLUGIN_REQUEST", action: "call", id: 3, method: "figures", args: "{}", channel: open.channel });
    });
    it("the page's own channel names no view", async () => {
        const p = await ready();
        p.link.open(undefined, {});
        expect(p.posted[0].message).toMatchObject({ action: "open" });
        expect("view" in p.posted[0].message).toBe(false);
    });
    it("a frame that speaks another protocol is not used", async () => {
        const p = page();
        const linked = connect(p.doc, p.win, HERE);
        p.hear({ type: "CLIENT_HOST_READY", protocol: 2 });
        await expect(linked).rejects.toThrow("another protocol");
    });
    it("what a channel hears is its own: a reply, an event, a state, the host's question; each to the channel named and no other", async () => {
        const p = await ready();
        const got: Record<string, unknown[]> = { a: [], b: [] };
        const handlers = (name: string) => ({
            state: (s: State) => void got[name].push(["state", s.user]),
            reply: (id: number, ok: boolean, text: string) => void got[name].push(["reply", id, ok, text]),
            event: (event: string, json: string) => void got[name].push(["event", event, json]),
            present: (route: string, request: string) => void got[name].push(["present", route, request]),
            ask: (id: number, method: string, json: string) => void got[name].push(["ask", id, method, json]),
        });
        p.link.open("tokens", handlers("a"));
        p.link.open("ipfs", handlers("b"));
        const [a, b] = p.posted.map((m) => m.message.channel);
        const say = (channel: string, payload: unknown) => p.hear({ type: "CLIENT_PLUGIN_MESSAGE", channel, payload });
        say(a, { kind: "state", state: { status: "live", reason: "", user: "alice", service: "tokens", session: 1 } });
        say(a, { kind: "reply", id: 3, ok: true, json: "[1]" });
        say(a, { kind: "reply", id: 4, ok: false, source: "plugin", message: "declined: no" });
        say(b, { kind: "event", session: 1, name: "said", json: "{}" });
        say(b, { kind: "host-ask", id: 9, method: "pick_files", json: "{}" });
        say(b, { kind: "present", session: 1, route: "r", request: "q", asker: "x", origin: "y" });
        say("nobody", { kind: "reply", id: 3, ok: true, json: "[2]" });
        expect(got.a).toEqual([["state", "alice"], ["reply", 3, true, "[1]"], ["reply", 4, false, "declined: no"]]);
        expect(got.b).toEqual([["event", "said", "{}"], ["ask", 9, "pick_files", "{}"], ["present", "r", "q"]]);
    });
    it("REFUSED: a message of another origin, or of another window, though it names a channel of this page's", async () => {
        const p = await ready();
        const got: unknown[] = [];
        p.link.open("tokens", { reply: (id, ok, text) => void got.push([id, ok, text]) });
        const channel = p.posted[0].message.channel;
        const message = { type: "CLIENT_PLUGIN_MESSAGE", channel, payload: { kind: "reply", id: 1, ok: true, json: "\"evil\"" } };
        p.hear(message, "https://tokens.net.example:8443");
        p.hear(message, "http://supervisor.net.example:8443");
        p.hear(message, SUPERVISOR, { postMessage: () => undefined });
        expect(got).toEqual([]);
        p.hear(message);
        expect(got).toEqual([[1, true, "\"evil\""]]);
    });
    it("a live query is opened by number with its bytes as they are, and let go of by that number", async () => {
        const p = await ready();
        const channel = p.link.open("profiles", {});
        channel.live(4, Uint8Array.of(1, 2, 0xab));
        channel.liveStop(4);
        const [open, live, stop] = p.posted.map((m) => m.message);
        expect(live).toEqual({ type: "CLIENT_PLUGIN_REQUEST", channel: open.channel, action: "live", id: 4, query: Uint8Array.of(1, 2, 0xab) });
        expect(stop).toEqual({ type: "CLIENT_PLUGIN_REQUEST", channel: open.channel, action: "live-stop", id: 4 });
    });
    it("a live query's answers and its end are its channel's, and are not taken for the answer to what was asked by number", async () => {
        const p = await ready();
        const got: unknown[] = [];
        const channel = p.link.open("profiles", {
            live: (id, answer) => void got.push(["live", id, answer]),
            liveEnd: (id, why) => void got.push(["end", id, why]),
        });
        // Something asked by number waits, under the number the live query has too.
        let views: unknown = "not answered";
        void channel.ask("views", { apps: ["www"] }).then((answer) => (views = answer));
        const { channel: name, id } = p.posted.at(-1)!.message;
        const say = (payload: unknown) => p.hear({ type: "CLIENT_PLUGIN_MESSAGE", channel: name, payload });
        say({ kind: "live", id, block: 9, pending: true, followed: false, answer: Uint8Array.of(5, 6) });
        say({ kind: "live", id, block: 10, pending: false, followed: true, answer: new Uint8Array() });
        say({ kind: "live-end", id, message: "not-signed-in: sign in first" });
        say({ kind: "live-end", id: 77 });
        expect(got).toEqual([
            ["live", id, { block: 9, pending: true, followed: false, answer: Uint8Array.of(5, 6) }],
            ["live", id, { block: 10, pending: false, followed: true, answer: new Uint8Array() }],
            ["end", id, "not-signed-in: sign in first"],
            ["end", 77, undefined],
        ]);
        await Promise.resolve();
        expect(views).toBe("not answered");
        say({ kind: "views", id, apps: ["www"] });
        await Promise.resolve();
        expect(views).toMatchObject({ apps: ["www"] });
    });
    it("what is asked by number is answered once, to whoever asked", async () => {
        const p = await ready();
        const channel = p.link.open(undefined, {});
        const asked = channel.ask("views", { apps: ["www"] });
        const request = p.posted.at(-1)!.message;
        expect(request).toMatchObject({ action: "views", apps: ["www"] });
        p.hear({ type: "CLIENT_PLUGIN_MESSAGE", channel: request.channel, payload: { kind: "views", id: request.id, apps: ["www"] } });
        expect(await asked).toMatchObject({ apps: ["www"] });
        channel.answer(5, true, "[]");
        expect(p.posted.at(-1)!.message).toMatchObject({ action: "host-answer", id: 5, ok: true, json: "[]" });
    });
});

describe("in the dock (gofractally/psibase#2444): the same requests, to the dock, and no frame of this page's own", () => {
    const DOCK = "https://home.net.example:8443";
    const docked = async () => {
        type Posted = Record<string, unknown> & { channel: string; id: number };
        const posted: { message: Posted; target: string }[] = [];
        const parent = { postMessage: (message: Posted, target: string) => void posted.push({ message, target }) };
        let made = 0;
        type Heard = { data: unknown; origin: string; source: unknown };
        const listeners: ((event: Heard) => void)[] = [];
        const doc = { createElement: () => (made++, {}), body: { appendChild: () => made++ } } as unknown as Document;
        const win = { parent, addEventListener: (_: string, fn: (event: Heard) => void) => void listeners.push(fn) } as unknown as Window;
        const hear = (data: unknown, origin = DOCK, source: unknown = parent) => listeners.forEach((fn) => fn({ data, origin, source }));
        const link = await connect(doc, win, HERE, true);
        return { link, posted, hear, made: () => made, parent };
    };
    it("makes no frame, waits for nothing, and posts to its parent at the dock's origin only", async () => {
        const d = await docked();
        expect(d.made()).toBe(0);
        const channel = d.link.open("tokens", {});
        channel.call(3, "figures", "{}");
        expect(d.posted.map((p) => p.target)).toEqual([DOCK, DOCK]);
        expect(d.posted[0].message).toMatchObject({ type: "CLIENT_PLUGIN_REQUEST", action: "open", view: "tokens" });
        expect(d.posted[1].message).toMatchObject({ type: "CLIENT_PLUGIN_REQUEST", action: "call", id: 3, method: "figures", channel: d.posted[0].message.channel });
    });
    it("takes what comes back only from its parent's window at the dock's origin", async () => {
        const d = await docked();
        const states: State[] = [];
        d.link.open("tokens", { state: (s) => states.push(s) });
        const channel = d.posted[0].message.channel;
        const message = { type: "CLIENT_PLUGIN_MESSAGE", channel, payload: { kind: "state", state: { status: "live", reason: "", user: "alice", service: "tokens", session: 1 } } };
        d.hear(message, "https://evil.example");
        d.hear(message, SUPERVISOR);
        d.hear(message, DOCK, { postMessage: () => undefined });
        expect(states).toEqual([]);
        d.hear(message);
        expect(states.map((s) => s.user)).toEqual(["alice"]);
    });
});

describe("in the dock, a terminal that is not entered as the dock's account", () => {
    it("waits (the dock has the press for it) when its own host says nobody, somebody else, or nothing", () => {
        expect(waitsForDock({ account: "alice" }, null)).toBe(true);
        expect(waitsForDock({ account: "alice" }, "bob")).toBe(true);
        expect(waitsForDock({ account: "alice" }, undefined)).toBe(true);
    });
    it("starts when its own host says the dock's account", () => {
        expect(waitsForDock({ account: "alice" }, "alice")).toBe(false);
    });
    it("starts as ever on a page of its own, and in a dock that names no account", () => {
        expect(waitsForDock(null, null)).toBe(false);
        expect(waitsForDock(null, "alice")).toBe(false);
        expect(waitsForDock({ account: null }, null)).toBe(false);
    });
});
