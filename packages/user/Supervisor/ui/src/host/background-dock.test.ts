// @vitest-environment node
// The dock's four actions on the person's switches "Background transactions" (background-dock.ts;
// ../../../BACKGROUND-SEND.md): only the dock's top page reaches them, the list is of who is signed in and comes
// again when a switch changes, and an answer is handed to the host of the page the question was put on. And who may
// hear that an app sent a transaction in the background: the same top page, entered as the account it was sent as.
import { describe, expect, it } from "vitest";

import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";

import { type DockBackgroundAnswer, type DockBackgroundDeps, dockBackgroundMessage, dockBackgrounds, hearsActed, isDockBackgroundRequest } from "./background-dock";
import { memoryBackground } from "./background-store";
import { SHOWN_AT_LEAST_MS, isDockOutsideRequest } from "./outside-dock";

const MINE = "https://supervisor.net.example";
const DOCK = "https://home.net.example";
const CHAIN = "c0ffee";
const REASON = "Cancel your orders when they expire";

/** A frame of the supervisor whose parent is the top window (the dock's page, when the origin says so). */
const made = (over: Partial<DockBackgroundDeps> = {}) => {
    const top = { name: "top" };
    const store = memoryBackground();
    const handed: unknown[][] = [];
    const who = { user: "alice" };
    const deps: DockBackgroundDeps = {
        mine: MINE,
        frame: { parent: top, top },
        user: async () => who.user,
        chain: async () => CHAIN,
        store,
        // (This frame has one page the dock carries: of ex, on the channel `ex:1:main`.)
        answered: (origin, source, channel, ask, answer) => (handed.push([origin, source, channel, ask, answer]), channel === "ex:1:main"),
        ...over,
    };
    const dock = dockBackgrounds(deps);
    /** What came after the first answer of a live list, and who waits for the next. */
    const later: DockBackgroundAnswer[] = [];
    const waits: (() => void)[] = [];
    const tell = (answer: DockBackgroundAnswer) => (later.push(answer), waits.splice(0).forEach((run) => run()));
    /** The `n`-th list that came later. */
    const laterList = (n: number) =>
        new Promise<DockBackgroundAnswer>((resolve) => {
            const look = () => (later.length >= n ? resolve(later[n - 1]) : void waits.push(look));
            look();
        });
    let last = 0;
    const send = (action: string, rest: object = {}, from: { origin?: string; source?: unknown; channel?: string } = {}) =>
        dock.answer(
            {
                origin: from.origin ?? DOCK,
                source: "source" in from ? from.source : top,
                data: { type: CLIENT_PLUGIN_REQUEST, channel: from.channel ?? "dock", action, id: ++last, ...rest } as never,
            },
            tell,
        );
    /** An answer to question 4, shown for a second and a half, on the page's channel; `said` is the message's three members as they are sent (one left out is not sent). */
    const answer = (answer: unknown, shown_ms: unknown = 1500, from: Parameters<typeof send>[2] = {}) => send("background-answer", { ask: 4, answer, shown_ms }, { channel: "ex:1:main", ...from });
    const answerSaid = (said: object) => send("background-answer", said, { channel: "ex:1:main" });
    return { top, store, deps, dock, send, answer, answerSaid, handed, later, laterList, who, last: () => last };
};
const rows = (answer: DockBackgroundAnswer) => (answer.ok ? answer.apps?.map((r) => [r.app, r.on, r.reason]) : answer.why);

describe("the dock's background switches: the messages", () => {
    it("are these four actions with a numbered id, and nothing the page library's requests or the outside list's are", () => {
        for (const action of ["background-answer", "background-list", "background-unwatch", "background-set"]) {
            const m = { type: CLIENT_PLUGIN_REQUEST, channel: "dock", action, id: 1 };
            expect(isDockBackgroundRequest(m)).toBe(true);
            expect(isClientPluginRequest(m) || isDockOutsideRequest(m)).toBe(false);
        }
        expect(isDockBackgroundRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "dock", action: "background-list" })).toBe(false);
        expect(isDockBackgroundRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "dock", action: "outside-list", id: 1 })).toBe(false);
        expect(isDockBackgroundRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "dock", action: "background-clear", id: 1 })).toBe(false);
        expect(isDockBackgroundRequest({ type: "other", channel: "dock", action: "background-list", id: 1 })).toBe(false);
        expect(isDockBackgroundRequest(null)).toBe(false);
    });

    it("are answered in the envelope the dock's `call` is answered in", () => {
        expect(dockBackgroundMessage("dock", { id: 7, ok: false, why: "not-asked" })).toEqual({
            type: CLIENT_PLUGIN_MESSAGE,
            channel: "dock",
            action: "reply",
            id: 7,
            ok: false,
            why: "not-asked",
            payload: { kind: "reply", id: 7, ok: false, why: "not-asked" },
        });
    });
});

describe("ONLY THE DOCK'S TOP PAGE reads and turns the switches, on its own channel", () => {
    it("an app's page, a frame of the dock's origin that is not the top, the dock's page in a frame, a window nobody names: refused, and nothing is read or changed", async () => {
        const h = made();
        await h.store.set(CHAIN, "alice", "ex", false, REASON);
        const others: Parameters<typeof h.send>[2][] = [
            { origin: "https://ex.net.example" }, // an app's page (it may name its channel `dock`)
            { origin: "https://homes.net.example" },
            { origin: "http://home.net.example" }, // another scheme
            { origin: "https://home.net.example:8443" }, // another port
            { source: { name: "a frame under the top" } }, // the dock's origin, not this frame's parent
            { source: null },
        ];
        for (const from of others) {
            expect(await h.send("background-list", { live: true }, from), JSON.stringify(from)).toEqual({ id: h.last(), ok: false, why: "not-the-dock" });
            expect(await h.send("background-set", { app: "ex", on: true }, from)).toEqual({ id: h.last(), ok: false, why: "not-the-dock" });
            expect(await h.answer("allow", 1500, from)).toEqual({ id: h.last(), ok: false, why: "not-the-dock" });
        }
        expect(h.handed).toEqual([]);
        expect((await h.store.list(CHAIN, "alice")).map((r) => r.on)).toEqual([false]);
        // (And none of them was given a live list: a change tells nobody.)
        await h.store.set(CHAIN, "alice", "chat", false, REASON);
        expect(h.later).toEqual([]);
    });

    it("the dock's page that is this frame's parent but NOT the top window is refused", async () => {
        const parent = { name: "the dock's page, in somebody's frame" };
        const h = made({ frame: { parent, top: { name: "top" } } });
        expect(await h.send("background-list", {}, { source: parent })).toEqual({ id: 1, ok: false, why: "not-the-dock" });
    });

    it("the list and a switch are the dock's own channel's: on a page's channel, or the dock's channel to an app's plugin, refused", async () => {
        const h = made();
        await h.store.set(CHAIN, "alice", "ex", false, REASON);
        for (const channel of ["ex:1:main", "dock/ex", "Dock", ""]) {
            expect(await h.send("background-list", {}, { channel }), channel).toEqual({ id: h.last(), ok: false, why: "not-the-dock" });
            expect(await h.send("background-set", { app: "ex", on: true }, { channel })).toEqual({ id: h.last(), ok: false, why: "not-the-dock" });
            expect(await h.send("background-unwatch", {}, { channel })).toEqual({ id: h.last(), ok: false, why: "not-the-dock" });
        }
        expect((await h.store.list(CHAIN, "alice")).map((r) => r.on)).toEqual([false]);
    });
});

describe("`background-list`: the apps that asked, with their switch, of who is signed in", () => {
    it("is who is signed in NOW, read by the frame: another account's rows are not in it, and nobody signed in is refused", async () => {
        const h = made();
        await h.store.set(CHAIN, "alice", "ex", true, REASON);
        await h.store.set(CHAIN, "alice", "chat", false, "Send what you wrote while away");
        await h.store.set(CHAIN, "bob", "tokens", true, REASON);
        await h.store.set("another-chain", "alice", "notes", true, REASON);
        expect(rows(await h.send("background-list"))).toEqual([
            ["chat", false, "Send what you wrote while away"],
            ["ex", true, REASON],
        ]);
        h.who.user = "bob";
        expect(rows(await h.send("background-list"))).toEqual([["tokens", true, REASON]]);
        h.who.user = "";
        expect(await h.send("background-list")).toEqual({ id: 3, ok: false, why: "not-signed-in" });
        expect(await h.send("background-set", { app: "ex", on: false })).toEqual({ id: 4, ok: false, why: "not-signed-in" });
    });

    it("the frame asks who is entered for the ORIGIN that sent the message", async () => {
        const asked: string[] = [];
        const h = made({ user: async (origin) => (asked.push(origin), "alice") });
        await h.send("background-list");
        expect(asked).toEqual([DOCK]);
    });

    it("LIVE: the same message, with the same id, comes again after every change, from whoever made it; a plain list comes once", async () => {
        const h = made();
        await h.store.set(CHAIN, "alice", "ex", false, REASON);
        // A plain list: one answer, and a change tells nobody.
        expect(rows(await h.send("background-list"))).toEqual([["ex", false, REASON]]);
        await h.store.set(CHAIN, "alice", "ex", true);
        expect(h.later).toEqual([]);
        const first = await h.send("background-list", { live: true });
        expect(rows(first)).toEqual([["ex", true, REASON]]);
        // The dock turns it off.
        expect(await h.send("background-set", { app: "ex", on: false })).toEqual({ id: 3, ok: true });
        expect(await h.laterList(1)).toEqual({ id: first.id, ok: true, apps: [expect.objectContaining({ app: "ex", on: false, reason: REASON })] });
        // An app's question was answered (the host wrote the row).
        await h.store.set(CHAIN, "alice", "chat", true, "Send what you wrote while away");
        expect(rows(await h.laterList(2))).toEqual([["chat", true, "Send what you wrote while away"], ["ex", false, REASON]]);
        expect(h.later).toHaveLength(2);
    });

    it("LIVE: each list told is read at its change; who is signed in is read again for each", async () => {
        const h = made();
        await h.store.set(CHAIN, "alice", "ex", false, REASON);
        await h.store.set(CHAIN, "bob", "tokens", true, REASON);
        await h.send("background-list", { live: true });
        h.who.user = "bob";
        await h.store.set(CHAIN, "bob", "tokens", false);
        expect(rows(await h.laterList(1))).toEqual([["tokens", false, REASON]]);
        h.who.user = "";
        await h.store.set(CHAIN, "alice", "ex", true);
        expect(await h.laterList(2)).toEqual({ id: 1, ok: false, why: "not-signed-in" });
    });

    it("LIVE: over at `background-unwatch` of its id, when another live list replaces it, and when the frame stops", async () => {
        const h = made();
        await h.store.set(CHAIN, "alice", "ex", false, REASON);
        const one = await h.send("background-list", { live: true });
        // Another id's unwatch ends nothing.
        expect(await h.send("background-unwatch")).toEqual({ id: 2, ok: true });
        await h.store.set(CHAIN, "alice", "ex", true);
        expect((await h.laterList(1)).id).toBe(one.id);
        // Replaced: only the new one is told.
        const two = await h.send("background-list", { live: true });
        await h.store.set(CHAIN, "alice", "ex", false);
        expect((await h.laterList(2)).id).toBe(two.id);
        expect(h.later.map((l) => l.id)).toEqual([one.id, two.id]);
        // Unwatched by its id: nothing more.
        expect(await h.dock.answer({ origin: DOCK, source: h.top, data: { type: CLIENT_PLUGIN_REQUEST, channel: "dock", action: "background-unwatch", id: two.id } }, () => undefined)).toEqual({ id: two.id, ok: true });
        await h.store.set(CHAIN, "alice", "ex", true);
        // Stopped: a third one is told nothing either.
        const three = await h.send("background-list", { live: true });
        h.dock.stop();
        await h.store.set(CHAIN, "alice", "ex", false);
        // (A plain list after it has been read: every change before it was seen by whoever watched.)
        expect(rows(await h.send("background-list"))).toEqual([["ex", false, REASON]]);
        expect(h.later.map((l) => l.id)).toEqual([one.id, two.id]);
        expect(three.ok).toBe(true);
    });

    it("a list that is refused is not live", async () => {
        const h = made();
        h.who.user = "";
        expect(await h.send("background-list", { live: true })).toEqual({ id: 1, ok: false, why: "not-signed-in" });
        h.who.user = "alice";
        await h.store.set(CHAIN, "alice", "ex", true, REASON);
        expect(rows(await h.send("background-list"))).toEqual([["ex", true, REASON]]);
        expect(h.later).toEqual([]);
    });

    it("storage the browser refuses is said as that", async () => {
        const broken = memoryBackground();
        const h = made({ store: { ...broken, list: async () => Promise.reject(new Error("refused")), get: async () => Promise.reject(new Error("refused")) } });
        expect(await h.send("background-list")).toEqual({ id: 1, ok: false, why: "unavailable" });
        expect(await h.send("background-set", { app: "ex", on: true })).toEqual({ id: 2, ok: false, why: "unavailable" });
    });
});

describe("`background-set`: the dock turns the switch of an app that asked", () => {
    it("on and off, for who is signed in, and the reason the app gave stays", async () => {
        const h = made();
        await h.store.set(CHAIN, "alice", "ex", false, REASON);
        await h.store.set(CHAIN, "bob", "ex", false, REASON);
        expect(await h.send("background-set", { app: "ex", on: true })).toEqual({ id: 1, ok: true });
        expect((await h.store.list(CHAIN, "alice")).map((r) => [r.app, r.on, r.reason])).toEqual([["ex", true, REASON]]);
        expect((await h.store.list(CHAIN, "bob")).map((r) => r.on)).toEqual([false]);
        expect(await h.send("background-set", { app: "ex", on: false })).toEqual({ id: 2, ok: true });
        expect((await h.store.list(CHAIN, "alice")).map((r) => [r.app, r.on, r.reason])).toEqual([["ex", false, REASON]]);
    });

    it("an app that never asked has no switch to turn (`not-asked`), and none is made", async () => {
        const h = made();
        await h.store.set(CHAIN, "bob", "ex", false, REASON);
        expect(await h.send("background-set", { app: "ex", on: true })).toEqual({ id: 1, ok: false, why: "not-asked" });
        expect(await h.store.list(CHAIN, "alice")).toEqual([]);
    });

    it("what is not an app's name with true or false is refused (`not-an-app`)", async () => {
        const h = made();
        await h.store.set(CHAIN, "alice", "ex", false, REASON);
        for (const rest of [{ app: "Ex", on: true }, { app: "ex/view", on: true }, { app: 7, on: true }, { on: true }, { app: "ex", on: "true" }, { app: "ex", on: 1 }, { app: "ex" }])
            expect(await h.send("background-set", rest), JSON.stringify(rest)).toEqual({ id: h.last(), ok: false, why: "not-an-app" });
        expect((await h.store.list(CHAIN, "alice")).map((r) => r.on)).toEqual([false]);
    });
});

describe("`background-answer`: the dock's answer to an app's question", () => {
    it("is handed to the host of the page it names, with the window and the origin that sent it", async () => {
        const h = made();
        expect(await h.answer("allow")).toEqual({ id: 1, ok: true });
        expect(await h.answer("not-now", 0)).toEqual({ id: 2, ok: true });
        expect(await h.answer("undecided", 0)).toEqual({ id: 3, ok: true });
        expect(h.handed).toEqual([
            [DOCK, h.top, "ex:1:main", 4, "allow"],
            [DOCK, h.top, "ex:1:main", 4, "not-now"],
            [DOCK, h.top, "ex:1:main", 4, "undecided"],
        ]);
        // (It writes nothing itself: the host knows whether the question is still up.)
        expect(await h.store.list(CHAIN, "alice")).toEqual([]);
    });

    it("THE QUESTION WAS UP: an allow pressed sooner than the least time is refused (`too-soon`); a no needs no time", async () => {
        const h = made();
        expect(await h.answer("allow", SHOWN_AT_LEAST_MS - 1)).toEqual({ id: 1, ok: false, why: "too-soon" });
        expect(h.handed).toEqual([]);
        expect(await h.answer("allow", SHOWN_AT_LEAST_MS)).toEqual({ id: 2, ok: true });
        expect(await h.answer("not-now", 1)).toEqual({ id: 3, ok: true });
        expect(h.handed.map((a) => a[4])).toEqual(["allow", "not-now"]);
    });

    it("what is not one of the three answers to a numbered question, with a time, is refused (`not-an-answer`)", async () => {
        const h = made();
        const good = { ask: 4, answer: "allow", shown_ms: 1500 };
        for (const said of [
            { ...good, answer: "yes" },
            { ...good, answer: true },
            { ask: 4, shown_ms: 1500 },
            { ...good, shown_ms: "1500" },
            { ask: 4, answer: "allow" },
            { ...good, shown_ms: Number.NaN },
            { ...good, ask: "4" },
            { ...good, ask: 1.5 },
            { answer: "allow", shown_ms: 1500 },
            // (A no needs no time on the screen, and still says one.)
            { ask: 4, answer: "not-now" },
        ])
            expect(await h.answerSaid(said), JSON.stringify(said)).toEqual({ id: h.last(), ok: false, why: "not-an-answer" });
        expect(h.handed).toEqual([]);
        expect(await h.answerSaid(good)).toEqual({ id: h.last(), ok: true });
    });

    it("a channel that is no page of an app the dock carries is refused (`not-a-page`)", async () => {
        const h = made();
        expect(await h.answer("allow", 1500, { channel: "dock/ex" })).toEqual({ id: 1, ok: false, why: "not-a-page" });
        expect(await h.answer("allow", 1500, { channel: "dock" })).toEqual({ id: 2, ok: false, why: "not-a-page" });
    });
});

describe("who may hear that an app sent a transaction in the background (`dock-background-acted`)", () => {
    it("THE DOCK'S TOP PAGE, entered now as the account it was sent as: yes", async () => {
        const h = made();
        expect(await hearsActed(h.deps, { origin: DOCK, window: h.top }, "alice")).toBe(true);
    });

    it("NOT ANOTHER WINDOW: an app's page (in the top window at its own address, or in a frame of the dock), a page of the dock's origin that is not this frame's parent, the dock framed by another page, the dock at another scheme", async () => {
        const h = made();
        const frame = { name: "a frame of the dock" };
        // (Each is who the frame would otherwise tell: a window that opened a channel here.)
        expect(await hearsActed(h.deps, { origin: "https://ex.net.example", window: h.top }, "alice")).toBe(false);
        expect(await hearsActed(h.deps, { origin: "https://ex.net.example", window: frame }, "alice")).toBe(false);
        expect(await hearsActed(h.deps, { origin: DOCK, window: frame }, "alice")).toBe(false);
        expect(await hearsActed(h.deps, { origin: DOCK, window: null }, "alice")).toBe(false);
        expect(await hearsActed(h.deps, { origin: "http://home.net.example", window: h.top }, "alice")).toBe(false);
        // The dock is this frame's parent, and another site's page is above it.
        const framed = made({ frame: { parent: frame, top: { name: "another site" } } });
        expect(await hearsActed(framed.deps, { origin: DOCK, window: frame }, "alice")).toBe(false);
    });

    it("NOT A DOCK ENTERED AS ANOTHER ACCOUNT, as nobody, or one whose record cannot be read; and what no account sent is told to nobody", async () => {
        const h = made();
        h.who.user = "bob";
        expect(await hearsActed(h.deps, { origin: DOCK, window: h.top }, "alice")).toBe(false);
        const nobody = made({ user: async () => "" });
        expect(await hearsActed(nobody.deps, { origin: DOCK, window: nobody.top }, "alice")).toBe(false);
        // (A host that runs as nobody says it, and the dock is entered as nobody: still not told.)
        expect(await hearsActed(nobody.deps, { origin: DOCK, window: nobody.top }, "")).toBe(false);
        expect(await hearsActed(nobody.deps, { origin: DOCK, window: nobody.top }, undefined)).toBe(false);
        const unread = made({
            user: async () => {
                throw new Error("the record cannot be read");
            },
        });
        expect(await hearsActed(unread.deps, { origin: DOCK, window: unread.top }, "alice")).toBe(false);
    });
});
