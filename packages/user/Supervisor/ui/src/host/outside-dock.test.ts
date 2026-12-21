// @vitest-environment node
// The dock's four actions on the user's list of outside hosts (gofractally/psibase#2456; outside-dock.ts):
// who may send them, what the supervisor checks of a line, and that a line the dock added is what the
// EXISTING check (`outsideIfAllowed`, what `/outside.html` runs) goes by.
import { describe, expect, it, vi } from "vitest";

import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";

import { type OutsideRequest, outsideIfAllowed } from "./outside";
import { type DockOutsideDeps, MOST_HOSTS, SHOWN_AT_LEAST_MS, dockOutside, dockOutsideMessage, isDockOutsideRequest, showsApp } from "./outside-dock";
import { memoryOutside } from "./outside-store";

const MINE = "https://supervisor.net.example";
const DOCK = "https://home.net.example";
const CHAIN = "c0ffee";

/** A frame of the supervisor whose parent is the top window (the dock's page, when the origin says so). */
const made = (over: Partial<DockOutsideDeps> = {}) => {
    const top = { name: "top" };
    const store = memoryOutside();
    const deps: DockOutsideDeps = {
        mine: MINE,
        frame: { parent: top, top },
        user: async () => "alice",
        chain: async () => CHAIN,
        store,
        shows: (app) => app === "chat",
        ...over,
    };
    let last = 0;
    const send = (action: string, rest: object = {}, from: { origin?: string; source?: unknown; channel?: string } = {}) =>
        dockOutside(
            {
                origin: from.origin ?? DOCK,
                source: "source" in from ? from.source : top,
                data: { type: CLIENT_PLUGIN_REQUEST, channel: from.channel ?? "dock/chat", action, id: ++last, ...rest } as never,
            },
            deps,
        );
    const line = (host = "x-files.provider.example", app = "chat", via = "chat") => ({ app, via, host });
    const add = (l = line(), shown_ms = 1500, from?: Parameters<typeof send>[2]) => send("outside-add", { ...l, asked: { ...l, shown_ms } }, from);
    const refuse = (l = line(), shown_ms = 1500, from?: Parameters<typeof send>[2]) => send("outside-refuse", { ...l, asked: { ...l, shown_ms } }, from);
    /** The channel's app's lines as the dock is told them: [via, host, "allowed" | "refused"]. */
    const listed = async () => ((await send("outside-list")) as { lines: { via: string; host: string; refused?: true }[] }).lines.map((l) => [l.via, l.host, l.refused ? "refused" : "allowed"]);
    return { top, store, deps, send, line, add, refuse, listed, last: () => last };
};

const get: OutsideRequest = { host: "x-files.provider.example", method: "GET", path: "/block/1", contentType: "", body: new Uint8Array() };
const env = { fetch: (async () => new Response("bytes", { status: 200 })) as typeof fetch, setTimeout: () => 0, clearTimeout: () => undefined };

describe("the dock's outside list: the messages", () => {
    it("are these four actions with a numbered id, and nothing the page library's requests are", () => {
        for (const action of ["outside-list", "outside-add", "outside-refuse", "outside-remove"]) {
            const m = { type: CLIENT_PLUGIN_REQUEST, channel: "dock/chat", action, id: 1 };
            expect(isDockOutsideRequest(m)).toBe(true);
            expect(isClientPluginRequest(m)).toBe(false);
        }
        expect(isDockOutsideRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "dock/chat", action: "outside-list" })).toBe(false);
        expect(isDockOutsideRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "dock/chat", action: "call", id: 1, method: "m", args: "{}" })).toBe(false);
        // An unknown action on the channel is neither: it is dropped, as before.
        const unknown = { type: CLIENT_PLUGIN_REQUEST, channel: "dock/chat", action: "outside-clear", id: 1 };
        expect(isDockOutsideRequest(unknown) || isClientPluginRequest(unknown)).toBe(false);
        expect(isDockOutsideRequest(null)).toBe(false);
    });

    it("are answered in the envelope the dock's `call` is answered in", () => {
        expect(dockOutsideMessage("dock/chat", { id: 7, ok: false, why: "full" })).toEqual({
            type: CLIENT_PLUGIN_MESSAGE,
            channel: "dock/chat",
            action: "reply",
            id: 7,
            ok: false,
            why: "full",
            payload: { kind: "reply", id: 7, ok: false, why: "full" },
        });
    });
});

describe("the dock's outside list: add, list, remove", () => {
    it("adds a line, lists it with its time, removes it", async () => {
        const t = made();
        expect(await t.send("outside-list")).toEqual({ id: 1, ok: true, lines: [] });
        const before = Date.now();
        expect(await t.add()).toEqual({ id: 2, ok: true });
        const listed = await t.send("outside-list");
        expect(listed).toEqual({ id: 3, ok: true, lines: [{ app: "chat", via: "chat", host: "x-files.provider.example", at: expect.any(Number) }] });
        expect((listed as { lines: { at: number }[] }).lines[0].at).toBeGreaterThanOrEqual(before);
        expect(await t.send("outside-remove", t.line())).toEqual({ id: 4, ok: true });
        expect(await t.send("outside-list")).toEqual({ id: 5, ok: true, lines: [] });
    });

    it("lists only the channel's app's lines of who is signed in", async () => {
        const t = made();
        await t.store.set(CHAIN, "alice", "chat", "chat", "a.example", true);
        await t.store.set(CHAIN, "alice", "chat", "relay", "b.example", true);
        await t.store.set(CHAIN, "alice", "bridge", "chat", "c.example", true);
        await t.store.set(CHAIN, "bob", "chat", "chat", "d.example", true);
        await t.store.set("0ther", "alice", "chat", "chat", "e.example", true);
        const said = (await t.send("outside-list")) as { lines: { via: string; host: string }[] };
        expect(said.lines.map((l) => [l.via, l.host])).toEqual([["chat", "a.example"], ["relay", "b.example"]]);
    });

    it("an add said again changes nothing, and a remove of what is not there is ok", async () => {
        const t = made();
        expect(await t.add()).toMatchObject({ ok: true });
        const first = await t.store.list(CHAIN, "alice");
        await new Promise((r) => setTimeout(r, 3));
        expect(await t.add()).toMatchObject({ ok: true });
        expect(await t.store.list(CHAIN, "alice")).toEqual(first);
        expect(await t.send("outside-remove", t.line())).toMatchObject({ ok: true });
        expect(await t.send("outside-remove", t.line())).toMatchObject({ ok: true });
        expect(await t.send("outside-remove", t.line("never.added.example"))).toMatchObject({ ok: true });
        expect(await t.store.list(CHAIN, "alice")).toEqual([]);
    });

    it("a line through another app's plugin is its own line", async () => {
        const t = made();
        expect(await t.add(t.line("x-files.provider.example", "chat", "files"))).toMatchObject({ ok: true });
        expect(await t.store.has(CHAIN, "alice", "chat", "files", "x-files.provider.example")).toBe(true);
        expect(await t.store.has(CHAIN, "alice", "chat", "chat", "x-files.provider.example")).toBe(false);
    });

    it("after an add the existing check lets that plugin's request through, and after a remove refuses it again", async () => {
        const t = made();
        const who = { chain: CHAIN, user: "alice", app: "chat", via: "chat" };
        await expect(outsideIfAllowed(who, get, t.store.has, env)).rejects.toThrow(/not-allowed/);
        expect(await t.add()).toMatchObject({ ok: true });
        expect((await outsideIfAllowed(who, get, t.store.has, env)).status).toBe(200);
        // (The triple, exactly: not another plugin's app under this page, not this plugin under another page, not another user.)
        await expect(outsideIfAllowed({ ...who, via: "relay" }, get, t.store.has, env)).rejects.toThrow(/not-allowed/);
        await expect(outsideIfAllowed({ ...who, app: "bridge" }, get, t.store.has, env)).rejects.toThrow(/not-allowed/);
        await expect(outsideIfAllowed({ ...who, user: "bob" }, get, t.store.has, env)).rejects.toThrow(/not-allowed/);
        expect(await t.send("outside-remove", t.line())).toMatchObject({ ok: true });
        await expect(outsideIfAllowed(who, get, t.store.has, env)).rejects.toThrow(/not-allowed/);
    });
});

describe("the dock's outside list: who may say it", () => {
    const refusedAll = async (t: ReturnType<typeof made>, from: { origin?: string; source?: unknown; channel?: string }) => {
        expect(await t.send("outside-list", {}, from)).toEqual({ id: t.last(), ok: false, why: "not-the-dock" });
        expect(await t.add(t.line(), 1500, from)).toEqual({ id: t.last(), ok: false, why: "not-the-dock" });
        expect(await t.send("outside-remove", t.line(), from)).toEqual({ id: t.last(), ok: false, why: "not-the-dock" });
        expect(await t.store.list(CHAIN, "alice")).toEqual([]);
    };

    it("not an app's page, on its own channel or on one it names as the dock's", async () => {
        const t = made();
        await refusedAll(t, { origin: "https://chat.net.example", channel: "main" });
        await refusedAll(t, { origin: "https://chat.net.example", channel: "dock/chat" });
    });

    it("not the dock on a channel that is not `dock/<app>`", async () => {
        const t = made();
        for (const channel of ["dock", "chat:1:main", "chat:1:dock/chat", "dock/", "dock/Chat", "dock/chat/x", " dock/chat", "dock/a-very-long-name-of-an-app"]) await refusedAll(t, { channel });
    });

    it("not another origin: another network, another scheme, another port, the supervisor's own", async () => {
        const t = made();
        for (const origin of ["https://home.other.example", "http://home.net.example", "https://home.net.example:8443", "https://home.net.example.evil.example", MINE, "null", ""])
            await refusedAll(t, { origin });
    });

    it("not a window that is not this frame's parent", async () => {
        const t = made();
        await refusedAll(t, { source: { name: "another window" } });
        await refusedAll(t, { source: null });
    });

    it("not a nested frame: the parent that posts is not the top window, though its origin is the dock's", async () => {
        const top = { name: "top" };
        const parent = { name: "a frame under the top page" };
        const t = made({ frame: { parent, top } });
        await refusedAll(t, { source: parent });
        await refusedAll(t, { source: top });
    });

    it("nobody signed in: refused, and nothing is read or written", async () => {
        const t = made({ user: async () => "" });
        await t.store.set(CHAIN, "", "chat", "chat", "a.example", true).catch(() => undefined);
        expect(await t.send("outside-list")).toEqual({ id: 1, ok: false, why: "not-signed-in" });
        expect(await t.add()).toEqual({ id: 2, ok: false, why: "not-signed-in" });
        expect(await t.send("outside-remove", t.line())).toEqual({ id: 3, ok: false, why: "not-signed-in" });
    });

    it("the user is read at each message: after a switch the list is the other account's", async () => {
        let user = "alice";
        const t = made({ user: async () => user });
        await t.add();
        user = "bob";
        expect(await t.send("outside-list")).toMatchObject({ ok: true, lines: [] });
        expect(await t.store.has(CHAIN, "alice", "chat", "chat", "x-files.provider.example")).toBe(true);
    });
});

describe("the dock's outside list: what a line must be", () => {
    it("not a line for another app than the channel's", async () => {
        const t = made({ shows: () => true });
        expect(await t.add(t.line("x-files.provider.example", "bridge", "bridge"))).toMatchObject({ ok: false, why: "not-this-app" });
        expect(await t.add(t.line("x-files.provider.example", "bridge", "chat"))).toMatchObject({ ok: false, why: "not-this-app" });
        await t.store.set(CHAIN, "alice", "bridge", "bridge", "a.example", true);
        expect(await t.send("outside-remove", t.line("a.example", "bridge", "bridge"))).toMatchObject({ ok: false, why: "not-this-app" });
        expect((await t.store.list(CHAIN, "alice")).map((l) => l.app)).toEqual(["bridge"]);
        // The same line on its own app's channel is taken.
        expect(await t.add(t.line("x-files.provider.example", "bridge", "bridge"), 1500, { channel: "dock/bridge" })).toMatchObject({ ok: true });
    });

    it("not an add for an app no page of which is open under this dock; its list and a remove are answered", async () => {
        const t = made({ shows: () => false });
        await t.store.set(CHAIN, "alice", "chat", "chat", "a.example", true);
        expect(await t.add()).toMatchObject({ ok: false, why: "not-this-app" });
        expect(await t.send("outside-list")).toMatchObject({ ok: true, lines: [{ host: "a.example" }] });
        expect(await t.send("outside-remove", t.line("a.example"))).toMatchObject({ ok: true });
        expect(await t.store.list(CHAIN, "alice")).toEqual([]);
        // (The dock's own app: its page is the top page that is speaking.)
        expect(await t.add(t.line("x-files.provider.example", "home", "home"), 1500, { channel: "dock/home" })).toMatchObject({ ok: true });
    });

    it("an app's page is open under the dock when the dock carries a channel of it", () => {
        const dock = { origin: DOCK, shell: "home", closed: false };
        expect(showsApp([{ ...dock, name: "chat:1:main", app: "chat" }], "chat", DOCK)).toBe(true);
        // The dock's own channel to the app's plugin is not a page of the app.
        expect(showsApp([{ ...dock, name: "dock/chat", app: "chat" }], "chat", DOCK)).toBe(false);
        expect(showsApp([{ ...dock, name: "bridge:1:main", app: "bridge" }], "chat", DOCK)).toBe(false);
        expect(showsApp([{ ...dock, name: "chat:1:main", app: "chat", closed: true }], "chat", DOCK)).toBe(false);
        // A channel of another origin, or one this frame did not make as the dock's.
        expect(showsApp([{ ...dock, origin: "https://chat.net.example", name: "chat:1:main", app: "chat" }], "chat", DOCK)).toBe(false);
        expect(showsApp([{ ...dock, shell: undefined, name: "chat:1:main", app: "chat" }], "chat", DOCK)).toBe(false);
        expect(showsApp([{ ...dock, shell: "cli", name: "chat:1:main", app: "chat" }], "chat", DOCK)).toBe(false);
        expect(showsApp([], "chat", DOCK)).toBe(false);
    });

    it("not a line whose app, via or host is not of the form", async () => {
        const t = made();
        const bad = [
            t.line("X-Files.provider.example"),
            t.line("https://x-files.provider.example"),
            t.line("x-files.provider.example/path"),
            t.line("x-files.provider.example."),
            t.line("localhost"),
            t.line("10.0.0.1"),
            t.line("*.provider.example"),
            t.line("user@provider.example"),
            t.line(""),
            // A PORT IS TAKEN ONLY WHERE THE WHOLE HOST IS ONE (outside.ts `hostFault`, which has the rule and its own
            // tests): not a port that is none after a name, and not a port after what is no name.
            t.line("a.example:0"),
            t.line("10.0.0.1:8443"),
            t.line("x-files.provider.example", "chat", "Relay"),
            t.line("x-files.provider.example", "chat", "a".repeat(25)),
            t.line("x-files.provider.example", "chat", ""),
            { app: "chat", via: "chat", host: 7 },
            { app: "chat", via: 7, host: "a.example" },
            { app: "chat", via: "chat" },
            { app: 7, via: "chat", host: "a.example" },
        ];
        for (const l of bad) {
            expect(await t.send("outside-add", { ...l, asked: { ...l, shown_ms: 1500 } }), JSON.stringify(l)).toMatchObject({ ok: false, why: "not-a-line" });
            expect(await t.send("outside-remove", l), JSON.stringify(l)).toMatchObject({ ok: false, why: "not-a-line" });
        }
        expect(await t.store.list(CHAIN, "alice")).toEqual([]);
    });

    // THE DOCK WRITES A PORT TOO (a server a person named is seldom at the scheme's own port). The host is kept
    // exactly as it was written: a port is part of it, never dropped and never added.
    const hostsOf = async (t: ReturnType<typeof made>) => ((await t.send("outside-list")) as { lines: { host: string }[] }).lines.map((l) => l.host);

    it("a host with a port is a line: added, listed and removed exactly as written", async () => {
        const t = made();
        const ported = t.line("x-files.provider.example:8443");
        expect(await t.add(ported)).toEqual({ id: 1, ok: true });
        expect(await t.send("outside-list")).toEqual({ id: 2, ok: true, lines: [{ ...ported, at: expect.any(Number) }] });
        expect(await t.send("outside-remove", ported)).toEqual({ id: 3, ok: true });
        expect(await hostsOf(t)).toEqual([]);
    });

    it("after an add of a host with a port the existing check lets a request to THAT port through, and none to the name alone", async () => {
        const t = made();
        await t.add(t.line("x-files.provider.example:8443"));
        const reach = (host: string) =>
            outsideIfAllowed({ chain: CHAIN, user: "alice", app: "chat", via: "chat" }, { ...get, host }, t.store.has, env).then(
                (answer) => answer.status,
                (refused) => (/not-allowed/.test(String(refused)) ? "not-allowed" : String(refused)),
            );
        expect([await reach("x-files.provider.example:8443"), await reach("x-files.provider.example")]).toEqual([200, "not-allowed"]);
    });

    it("`a.example` and `a.example:8443` are two lines: neither is added, nor taken back, by the other", async () => {
        const t = made();
        const [plain, ported] = [t.line("a.example"), t.line("a.example:8443")];
        await t.add(plain);
        await t.add(ported);
        expect(await hostsOf(t)).toEqual(["a.example", "a.example:8443"]);
        await t.send("outside-remove", plain);
        expect(await hostsOf(t)).toEqual(["a.example:8443"]);
        await t.add(plain);
        await t.send("outside-remove", ported);
        expect(await hostsOf(t)).toEqual(["a.example"]);
    });

    it("not an add whose `asked` is not the same line", async () => {
        const t = made();
        const l = t.line();
        for (const asked of [
            undefined,
            null,
            "x-files.provider.example",
            { ...l },
            { ...l, shown_ms: "1500" },
            { ...l, shown_ms: Number.NaN },
            { ...l, host: "x-files.other.example", shown_ms: 1500 },
            { ...l, via: "relay", shown_ms: 1500 },
            { ...l, app: "bridge", shown_ms: 1500 },
            { app: "chat", via: "chat", shown_ms: 1500 },
        ])
            expect(await t.send("outside-add", { ...l, asked }), JSON.stringify(asked)).toMatchObject({ ok: false, why: "not-a-line" });
        expect(await t.store.list(CHAIN, "alice")).toEqual([]);
    });

    it("not an add whose question was up for less than 1200 ms", async () => {
        const t = made();
        expect(SHOWN_AT_LEAST_MS).toBe(1200);
        expect(await t.add(t.line(), 1199)).toMatchObject({ ok: false, why: "too-soon" });
        expect(await t.add(t.line(), 0)).toMatchObject({ ok: false, why: "too-soon" });
        expect(await t.add(t.line(), -1)).toMatchObject({ ok: false, why: "too-soon" });
        expect(await t.store.list(CHAIN, "alice")).toEqual([]);
        expect(await t.add(t.line(), 1200)).toMatchObject({ ok: true });
        // (Also for a line that is there: the question is checked before the list is read.)
        expect(await t.add(t.line(), 1199)).toMatchObject({ ok: false, why: "too-soon" });
    });

    it("not more than 16 hosts for one (app, via)", async () => {
        const t = made();
        expect(MOST_HOSTS).toBe(16);
        for (let n = 0; n < 16; n++) expect(await t.add(t.line(`h${n}.provider.example`))).toMatchObject({ ok: true });
        expect(await t.add(t.line("h16.provider.example"))).toMatchObject({ ok: false, why: "full" });
        expect((await t.store.list(CHAIN, "alice")).length).toBe(16);
        // One that is there is still the same answer; another via has its own sixteen; a remove makes room.
        expect(await t.add(t.line("h3.provider.example"))).toMatchObject({ ok: true });
        expect(await t.add(t.line("h16.provider.example", "chat", "files"))).toMatchObject({ ok: true });
        expect(await t.send("outside-remove", t.line("h0.provider.example"))).toMatchObject({ ok: true });
        expect(await t.add(t.line("h16.provider.example"))).toMatchObject({ ok: true });
    });

    it("adds sent together do not pass the bound between them", async () => {
        const t = made();
        const said = await Promise.all(Array.from({ length: 20 }, (_, n) => t.add(t.line(`h${n}.provider.example`))));
        expect(said.filter((s) => s.ok).length).toBe(16);
        expect(said.filter((s) => !s.ok).every((s) => !s.ok && s.why === "full")).toBe(true);
        expect((await t.store.list(CHAIN, "alice")).length).toBe(16);
    });

    it("a list that cannot be read or written is `unavailable`, not ok", async () => {
        const broken = { has: async () => false, list: async () => Promise.reject(new Error("no storage")), set: async () => Promise.reject(new Error("no storage")), refuse: async () => Promise.reject(new Error("no storage")) };
        const t = made({ store: broken });
        expect(await t.send("outside-list")).toMatchObject({ ok: false, why: "unavailable" });
        expect(await t.add()).toMatchObject({ ok: false, why: "unavailable" });
        expect(await t.refuse()).toMatchObject({ ok: false, why: "unavailable" });
        expect(await t.send("outside-remove", t.line())).toMatchObject({ ok: false, why: "unavailable" });
        // (And one that can be read and not written: neither answer is said to be kept.)
        const unwritable = { ...memoryOutside(), set: async () => Promise.reject(new Error("no storage")), refuse: async () => Promise.reject(new Error("no storage")) };
        const u = made({ store: unwritable });
        expect(await u.add()).toMatchObject({ ok: false, why: "unavailable" });
        expect(await u.refuse()).toMatchObject({ ok: false, why: "unavailable" });
        expect(await u.send("outside-list")).toMatchObject({ ok: true, lines: [] });
    });
});

describe("the dock's outside list: a refusal is a line of the same list", () => {
    const who = { chain: CHAIN, user: "alice", app: "chat", via: "chat" };
    const words = (store: { has: Parameters<typeof outsideIfAllowed>[2] }, over: object = {}) => outsideIfAllowed({ ...who, ...over }, get, store.has, env).then((a) => String(a.status), (e: Error) => e.message); // prettier-ignore

    it("`outside-refuse` writes the line refused: listed so, with its time, and the request is refused in the words of a host with no line", async () => {
        const t = made();
        const none = await words(t.store);
        expect(none).toMatch(/^not-allowed: /);
        const before = Date.now();
        expect(await t.refuse()).toEqual({ id: 1, ok: true });
        const said = (await t.send("outside-list")) as { lines: { at: number }[] };
        expect(said).toEqual({ id: 2, ok: true, lines: [{ app: "chat", via: "chat", host: "x-files.provider.example", at: expect.any(Number), refused: true }] });
        expect(said.lines[0].at).toBeGreaterThanOrEqual(before);
        expect(await words(t.store)).toBe(none);
    });

    it("`outside-remove` takes a refused line back as it takes an allowed one, and exactly that line", async () => {
        const t = made();
        await t.refuse();
        await t.refuse(t.line("b.example"));
        await t.add(t.line("c.example"));
        expect(await t.send("outside-remove", t.line())).toMatchObject({ ok: true });
        expect(await t.listed()).toEqual([["chat", "b.example", "refused"], ["chat", "c.example", "allowed"]]); // prettier-ignore
    });

    it("a refusal said again changes nothing", async () => {
        const t = made();
        await t.refuse();
        const first = await t.store.list(CHAIN, "alice");
        await new Promise((r) => setTimeout(r, 3));
        expect(await t.refuse()).toMatchObject({ ok: true });
        expect(await t.store.list(CHAIN, "alice")).toEqual(first);
    });

    it("the line is what the person last answered: refused after allowed lets nothing through, allowed after refused does, and it is one line", async () => {
        const t = made();
        await t.add();
        expect(await words(t.store)).toBe("200");
        expect(await t.refuse()).toMatchObject({ ok: true });
        expect(await t.listed()).toEqual([["chat", "x-files.provider.example", "refused"]]);
        expect(await words(t.store)).toMatch(/^not-allowed: /);
        expect(await t.add()).toMatchObject({ ok: true });
        expect(await t.listed()).toEqual([["chat", "x-files.provider.example", "allowed"]]);
        expect(await words(t.store)).toBe("200");
    });

    it("ONE ACCOUNT'S REFUSAL IS NOT ANOTHER'S: who is signed in at the message is whose line it is, and whose list is said", async () => {
        let user = "alice";
        const t = made({ user: async () => user });
        await t.refuse();
        user = "bob";
        expect(await t.listed()).toEqual([]);
        await t.add();
        expect(await words(t.store, { user: "bob" })).toBe("200");
        user = "alice";
        expect(await t.listed()).toEqual([["chat", "x-files.provider.example", "refused"]]);
        expect(await words(t.store)).toMatch(/^not-allowed: /);
    });

    it("lists only the channel's app's refusals", async () => {
        const t = made();
        await t.store.refuse(CHAIN, "alice", "chat", "chat", "a.example");
        await t.store.refuse(CHAIN, "alice", "bridge", "chat", "b.example");
        expect(await t.listed()).toEqual([["chat", "a.example", "refused"]]);
    });

    it("is taken under what an add is taken under: the dock's top page, somebody signed in, the channel's app with a page of it open, a line, its question, up long enough", async () => {
        const t = made();
        const l = t.line();
        expect(await t.refuse(l, 1500, { origin: "https://chat.net.example" })).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await t.refuse(l, 1500, { source: { name: "another window" } })).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await t.refuse(l, 1500, { channel: "chat:1:page" })).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await t.refuse(t.line("a.example", "bridge", "bridge"))).toMatchObject({ ok: false, why: "not-this-app" });
        expect(await t.refuse(t.line("a.example", "mail", "mail"), 1500, { channel: "dock/mail" })).toMatchObject({ ok: false, why: "not-this-app" });
        expect(await t.refuse(t.line("https://a.example"))).toMatchObject({ ok: false, why: "not-a-line" });
        expect(await t.send("outside-refuse", { ...l })).toMatchObject({ ok: false, why: "not-a-line" });
        expect(await t.send("outside-refuse", { ...l, asked: { ...l, host: "other.example", shown_ms: 1500 } })).toMatchObject({ ok: false, why: "not-a-line" });
        expect(await t.send("outside-refuse", { ...l, asked: { ...l } })).toMatchObject({ ok: false, why: "not-a-line" });
        expect(await t.refuse(l, SHOWN_AT_LEAST_MS - 1)).toMatchObject({ ok: false, why: "too-soon" });
        expect(await made({ user: async () => "" }).refuse()).toMatchObject({ ok: false, why: "not-signed-in" });
        expect(await t.store.list(CHAIN, "alice")).toEqual([]);
        expect(await t.refuse(l, SHOWN_AT_LEAST_MS)).toMatchObject({ ok: true });
    });

    it("a refused host has no place among the sixteen allowed", async () => {
        const t = made();
        for (let n = 0; n < 5; n++) await t.refuse(t.line(`no${n}.provider.example`));
        for (let n = 0; n < 16; n++) expect(await t.add(t.line(`h${n}.provider.example`)), `h${n}`).toMatchObject({ ok: true });
        expect(await t.add(t.line("h16.provider.example"))).toMatchObject({ ok: false, why: "full" });
        // (A refused line that is now allowed is one of the sixteen like any other.)
        expect(await t.add(t.line("no0.provider.example"))).toMatchObject({ ok: false, why: "full" });
        expect((await t.listed()).filter((l) => l[2] === "allowed").length).toBe(16);
    });

    it("of refused hosts one (app, via) keeps the sixteen last written: a seventeenth takes the oldest away, and nothing allowed", async () => {
        const t = made();
        const now = vi.spyOn(Date, "now");
        try {
            await t.add(t.line("allowed.provider.example"));
            for (let n = 0; n < 16; n++) {
                // (Written in an order that is not the hosts' own: the oldest is by its time.)
                now.mockReturnValue(1000 + ((n + 5) % 16));
                expect(await t.refuse(t.line(`no${String(n).padStart(2, "0")}.provider.example`))).toMatchObject({ ok: true });
            }
            now.mockReturnValue(5000);
            // One that is there again: nothing goes.
            expect(await t.refuse(t.line("no03.provider.example"))).toMatchObject({ ok: true });
            expect((await t.listed()).filter((l) => l[2] === "refused").length).toBe(16);
            expect(await t.refuse(t.line("no16.provider.example"))).toMatchObject({ ok: true });
            const refused = (await t.listed()).filter((l) => l[2] === "refused").map((l) => l[1]);
            expect(refused.length).toBe(16);
            // (no11 was written at the earliest time, 1000.)
            expect(refused).not.toContain("no11.provider.example");
            expect(refused).toContain("no16.provider.example");
            expect(await t.listed()).toContainEqual(["chat", "allowed.provider.example", "allowed"]);
            // Another plugin's refusals are counted by themselves.
            expect(await t.refuse(t.line("no00.provider.example", "chat", "files"))).toMatchObject({ ok: true });
            expect((await t.listed()).filter((l) => l[0] === "chat" && l[2] === "refused").length).toBe(16);
        } finally {
            now.mockRestore();
        }
    });
});
