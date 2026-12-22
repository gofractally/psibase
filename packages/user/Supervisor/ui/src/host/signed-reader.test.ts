// @vitest-environment node
// WHO MAY READ THE PERSON'S LOG (signed-reader.ts) AND WHO GIVES THE LEAVE (signed-dock.ts): an app reads nothing
// until the dock's top page, on the person's answer, writes its leave; then it reads the rows of the account its
// page is signed in as, on this network, and no other.
import { describe, expect, it } from "vitest";

import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";

import { type DockSignedAnswer, type DockSignedDeps, SHOWN_AT_LEAST_MS, dockSignedMessage, dockSigneds, isDockSignedRequest } from "./signed-dock";
import { answerOf } from "./signed-log";
import { NO_LEAVE, type SignedRequest, readSigned, signedWhose, spaceSigned, spaceWire, wireOf } from "./signed-reader";
import { LINE_BYTES, type SignedRow, TAB_CEILING, TAB_QUOTA, memorySigned, weightOf } from "./signed-rows";

const MINE = "https://supervisor.net.example";
const DOCK = "https://home.net.example";
const CHAIN = "c0ffee";

const row = (at: number, account = "alice", more: Partial<SignedRow> = {}): SignedRow => ({
    v: 1,
    name: `aa${String(at).padStart(8, "0")}`,
    at,
    path: "plugin",
    app: "wallet",
    account,
    to: "https://transact.net.example",
    id: "ab".repeat(32),
    actions: [{ sender: account, service: "tokens", method: "credit", size: 12 }],
    actionCount: 1,
    claims: 1,
    proofs: 1,
    size: 3,
    bytes: Uint8Array.of(1, 2, 255),
    ...more,
});
const ask = (more: Partial<SignedRequest> = {}): SignedRequest => ({ action: "signed", as: "alice", ...more });
const own = { app: "activity" };

describe("whose log a page's request is for", () => {
    it("the app is the origin's; the account is who the page is signed in as, and the request must mean that one", () => {
        expect(signedWhose("activity", own, "alice", ask())).toEqual({ ok: true, account: "alice", app: "activity", query: { rows: true } });
        expect(signedWhose("activity", own, "alice", ask({ as: "bob" }))).toMatchObject({ ok: false, code: "another-account" });
        expect(signedWhose("activity", own, "", ask())).toMatchObject({ ok: false, code: "another-account" });
        expect(signedWhose("activity", own, undefined, ask())).toMatchObject({ ok: false, code: "another-account" });
        expect(signedWhose("activity", own, "alice", ask({ as: undefined }))).toMatchObject({ ok: false, code: "another-account" });
    });
    it("in the dock the app is the one the dock made the channel for; no page names another app's channel", () => {
        expect(signedWhose("home", { app: "activity", shell: "home" }, "alice", ask())).toMatchObject({ ok: true, app: "activity" });
        expect(signedWhose("wallet", { app: "activity" }, "alice", ask())).toMatchObject({ ok: false, code: "refused" });
        expect(signedWhose("wallet", { app: "activity", shell: "home" }, "alice", ask())).toMatchObject({ ok: false, code: "refused" });
    });
    it("the terminal page is given nothing, and nothing is read in a role", () => {
        expect(signedWhose("shell", { app: "activity", shell: "shell" }, "alice", ask())).toMatchObject({ ok: false, code: "refused" });
        expect(signedWhose("home", { app: "activity", shell: "home", terminal: true }, "alice", ask())).toMatchObject({ ok: false, code: "refused" });
        const inRole = signedWhose("activity", own, "alice", ask(), "team");
        expect(inRole).toMatchObject({ ok: false, code: "refused" });
        expect((inRole as { message: string }).message).toContain("team");
    });
    it("a list is asked for with a time and a count; one row by its time and name", () => {
        expect(signedWhose("activity", own, "alice", ask({ before: 500, limit: 20 }))).toMatchObject({ ok: true, query: { rows: true, before: 500, limit: 20 } });
        expect(signedWhose("activity", own, "alice", ask({ at: 500, name: "aa00000500" }))).toMatchObject({ ok: true, query: { rows: false, at: 500, name: "aa00000500" } });
        for (const bad of [{ before: -1 }, { before: "1" }, { limit: 0 }, { limit: 1.5 }, { at: 5 }, { name: "aa00000500" }, { at: 5, name: "../x" }, { at: "5", name: "aa00000500" }])
            expect(signedWhose("activity", own, "alice", ask(bad as Partial<SignedRequest>)), JSON.stringify(bad)).toMatchObject({ ok: false, code: "refused" });
    });
});

describe("reading", () => {
    const made = async () => {
        const store = memorySigned();
        for (const at of [10, 20, 30]) await store.put(CHAIN, row(at));
        await store.put(CHAIN, row(25, "bob"));
        await store.put("beef", row(99));
        let folded = 0;
        const deps = { chain: async () => CHAIN, store: async () => store, fold: async () => void ++folded };
        const read = (request: Partial<SignedRequest> = {}, app = "activity", user = "alice") => {
            const whose = signedWhose(app, { app }, user, ask({ as: user, ...request }));
            if (!whose.ok) throw new Error(whose.message);
            if (!("rows" in whose.query)) throw new Error("not a reading of rows");
            return readSigned({ ...whose, query: whose.query }, deps);
        };
        return { store, read, folded: () => folded };
    };

    it("AN APP WITH NO LEAVE READS NOTHING, not even that there are rows; and nothing is folded for it", async () => {
        const { read, folded } = await made();
        expect(await read()).toEqual({ ok: false, code: "no-leave", message: NO_LEAVE });
        expect(folded()).toBe(0);
    });
    it("with the person's leave: that account's rows on this network, newest first, without their bytes", async () => {
        const { store, read, folded } = await made();
        await store.setReader(CHAIN, "alice", "activity", true);
        const said = await read();
        expect(said.ok && said.rows.map((r) => r.at)).toEqual([30, 20, 10]);
        expect(said.ok && said.more).toBe(false);
        expect(said.ok && said.rows.every((r) => r.account === "alice" && !("bytes" in r) && !("v" in r))).toBe(true);
        expect(folded()).toBe(1);
        // The leave is that app's and that account's: another app, and the same app for another account, read nothing.
        expect(await read({}, "wallet")).toMatchObject({ ok: false, code: "no-leave" });
        expect(await read({}, "activity", "bob")).toMatchObject({ ok: false, code: "no-leave" });
    });
    it("a count pages back, and says whether there is more", async () => {
        const { store, read } = await made();
        await store.setReader(CHAIN, "alice", "activity", true);
        const first = await read({ limit: 2 });
        expect(first.ok && [first.rows.map((r) => r.at), first.more]).toEqual([[30, 20], true]);
        const next = await read({ limit: 2, before: 20 });
        expect(next.ok && [next.rows.map((r) => r.at), next.more]).toEqual([[10], false]);
    });
    it("two rows of one millisecond, a reading that ends between them: there is more, and reading on from that time brings the other", async () => {
        const { store, read } = await made();
        await store.setReader(CHAIN, "alice", "activity", true);
        // The OLDEST two rows are twins (at 10): nothing is earlier than their time, and still one is not handed over.
        await store.put(CHAIN, row(10, "alice", { name: "bb00000010" }));
        const first = await read({ limit: 3 });
        expect(first.ok && [first.rows.map((r) => [r.at, r.name]), first.more]).toEqual([[[30, "aa00000030"], [20, "aa00000020"], [10, "bb00000010"]], true]);
        // From the last row's time + 1: the twin comes, with the row the page already has.
        const next = await read({ limit: 3, before: 11 });
        expect(next.ok && [next.rows.map((r) => r.name), next.more]).toEqual([["bb00000010", "aa00000010"], false]);
        // (Bounded by the time alone the twin would be passed over.)
        const passed = await read({ limit: 3, before: 10 });
        expect(passed.ok && passed.rows).toEqual([]);
    });
    it("one row by its time and name comes WITHOUT the bytes that were sent, and with them where the request says `whole`; one that is not there is no row", async () => {
        const { store, read } = await made();
        await store.setReader(CHAIN, "alice", "activity", true);
        const one = await read({ at: 20, name: "aa00000020" });
        expect(one.ok && one.rows).toHaveLength(1);
        expect(one.ok && "bytes" in one.rows[0]).toBe(false);
        const whole = await read({ at: 20, name: "aa00000020", whole: true });
        expect(whole.ok && whole.rows[0].bytes).toBe("0102ff");
        expect(await read({ at: 25, name: "aa00000025" })).toEqual({ ok: true, rows: [], more: false });
        // (`whole` is of one row: a list has no such word, and the word is `true` or nothing.)
        expect(signedWhose("activity", own, "alice", ask({ at: 20, name: "aa00000020", whole: 1 }))).toMatchObject({ ok: false, code: "refused" });
        expect(signedWhose("activity", own, "alice", ask({ at: 20, name: "aa00000020", whole: false }))).toMatchObject({ ok: false, code: "refused" });
        const listed = signedWhose("activity", own, "alice", ask({ whole: true }));
        expect(listed.ok && listed.query).toEqual({ rows: true });
    });
    it("a row says what the node's answer comes to, and whether the node named another transaction", () => {
        const inBlock = wireOf(row(1, "alice", { answer: answerOf(200, JSON.stringify({ level: "block", outcome: "ok", id: "ab".repeat(32), block: { number: 7, id: "cd".repeat(32) } }), 2) }), "list");
        expect(inBlock).toMatchObject({ state: "in-block", differs: false });
        const other = wireOf(row(1, "alice", { answer: answerOf(200, JSON.stringify({ level: "block", outcome: "ok", id: "ef".repeat(32), block: { number: 7, id: "cd".repeat(32) } }), 2) }), "list");
        expect(other.differs).toBe(true);
        expect(wireOf(row(1), "list").state).toBe("sent");
    });
    it("a store that cannot be read is `unavailable`; a fold that fails does not stop the reading", async () => {
        const { store, read } = await made();
        await store.setReader(CHAIN, "alice", "activity", true);
        const passed = signedWhose("activity", own, "alice", ask());
        if (!passed.ok || !("rows" in passed.query)) throw new Error("refused");
        const whose = { ...passed, query: passed.query };
        const failing = await readSigned(whose, {
            chain: async () => CHAIN,
            store: async () => {
                throw new Error("blocked");
            },
            fold: async () => undefined,
        });
        expect(failing).toMatchObject({ ok: false, code: "unavailable" });
        const foldFails = await readSigned(whose, { chain: async () => CHAIN, store: async () => store, fold: () => Promise.reject(new Error("no")) });
        expect(foldFails.ok && foldFails.rows).toHaveLength(3);
        expect((await read()).ok).toBe(true);
    });
});

describe("the dock gives and takes back the leave", () => {
    const PAGE = "activity:1:main";
    const made = (over: Partial<DockSignedDeps> = {}) => {
        const top = { name: "top" };
        const store = memorySigned();
        const deps: DockSignedDeps = {
            mine: MINE,
            frame: { parent: top, top },
            user: async () => "alice",
            chain: async () => CHAIN,
            store: async () => store,
            shows: (app) => app === "activity",
            // (One page of Activity is carried, on the channel PAGE, opened by the dock's top window.)
            pageApp: (origin, source, channel) => (origin === DOCK && source === top && channel === PAGE ? "activity" : undefined),
            keepAnswer: () => false,
            ...over,
        };
        const dock = dockSigneds(deps);
        const told: DockSignedAnswer[] = [];
        let last = 0;
        const send = (action: string, rest: object = {}, from: { origin?: string; source?: unknown; channel?: string } = {}) =>
            dock.answer({ origin: from.origin ?? DOCK, source: "source" in from ? from.source : top, data: { type: CLIENT_PLUGIN_REQUEST, channel: from.channel ?? "dock/activity", action, id: ++last, ...rest } as never }, (later) => void told.push(later));
        const allow = (app = "activity", shown_ms = 1500, from?: Parameters<typeof send>[2]) => send("signed-allow", { app, asked: { app, shown_ms } }, from);
        /** Lets the turns of a live list run. */
        const settle = async () => {
            for (let i = 0; i < 8; ++i) await Promise.resolve();
        };
        return { top, store, dock, send, allow, told, settle };
    };

    it("the five actions are the dock's own messages, and none is a request of the page library's", () => {
        for (const action of ["signed-leave", "signed-allow", "signed-deny", "signed-list", "signed-unwatch"]) {
            const m = { type: CLIENT_PLUGIN_REQUEST, channel: "dock/activity", action, id: 1 };
            expect(isDockSignedRequest(m)).toBe(true);
            expect(isClientPluginRequest(m)).toBe(false);
        }
        expect(isDockSignedRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "dock/activity", action: "signed-leave" })).toBe(false);
        expect(isDockSignedRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "dock/activity", action: "signed", id: 1, as: "alice" })).toBe(false);
        expect(dockSignedMessage("dock/activity", { id: 3, ok: true, allowed: false })).toEqual({ type: CLIENT_PLUGIN_MESSAGE, channel: "dock/activity", action: "reply", id: 3, ok: true, allowed: false, payload: { kind: "reply", id: 3, ok: true, allowed: false } });
    });
    it("given on the person's answer, it is what the reader goes by; taken back, the app reads nothing again", async () => {
        const { store, send, allow } = made();
        expect(await send("signed-leave")).toEqual({ id: 1, ok: true, allowed: false });
        expect(await allow()).toEqual({ id: 2, ok: true });
        expect(await store.mayRead(CHAIN, "alice", "activity")).toBe(true);
        expect(await send("signed-leave")).toMatchObject({ ok: true, allowed: true });
        // Said again: the same.
        expect(await allow()).toMatchObject({ ok: true });
        expect(await send("signed-deny", { app: "activity" })).toMatchObject({ ok: true });
        expect(await store.mayRead(CHAIN, "alice", "activity")).toBe(false);
        // The app has a line now, which says no, and when.
        const line = await send("signed-leave");
        expect(line).toMatchObject({ ok: true, allowed: false });
        expect(line.ok && typeof line.at).toBe("number");
        expect(await send("signed-deny", { app: "activity" })).toMatchObject({ ok: true });
    });
    it("ONLY THE DOCK'S TOP PAGE: another origin, a window that is not this frame's parent, a parent that is not the top, a channel that is none of the three", async () => {
        const { store, allow, send, top } = made();
        expect(await allow("activity", 1500, { origin: "https://activity.net.example" })).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await allow("activity", 1500, { origin: "https://home.evil.example" })).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await allow("activity", 1500, { source: { name: "another window" } })).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await allow("activity", 1500, { source: null })).toMatchObject({ ok: false, why: "not-the-dock" });
        // A channel that is no page the dock carries, and not the dock's own.
        expect(await allow("activity", 1500, { channel: "activity:2:other" })).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await allow("activity", 1500, { channel: "dockside" })).toMatchObject({ ok: false, why: "not-the-dock" });
        // The app's page itself, posting on its own channel's name from its own origin and window.
        expect(await allow("activity", 1500, { origin: "https://activity.net.example", source: { name: "the app's frame" }, channel: PAGE })).toMatchObject({ ok: false, why: "not-the-dock" });
        // The list is the dock's own channel's, and the line of one app is asked for on that app's.
        expect(await send("signed-list", {}, { channel: "dock/activity" })).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await send("signed-list", {}, { channel: PAGE })).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await send("signed-unwatch", {}, { channel: PAGE })).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await send("signed-leave", {}, { channel: "dock" })).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await send("signed-leave", {}, { channel: PAGE })).toMatchObject({ ok: false, why: "not-the-dock" });
        const nested = made({ frame: { parent: top, top: { name: "a page above the dock's" } } });
        expect(await nested.allow("activity", 1500, { source: top })).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await nested.send("signed-list", {}, { source: top, channel: "dock" })).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await store.readers(CHAIN, "alice")).toEqual([]);
    });
    it("nobody signed in: refused; the leave is the signed-in account's and no other's", async () => {
        expect(await made({ user: async () => "" }).allow()).toMatchObject({ ok: false, why: "not-signed-in" });
        expect(await made({ user: async () => "" }).send("signed-list", {}, { channel: "dock" })).toMatchObject({ ok: false, why: "not-signed-in" });
        const { store, allow } = made({ user: async () => "bob" });
        await allow();
        expect(await store.mayRead(CHAIN, "bob", "activity")).toBe(true);
        expect(await store.mayRead(CHAIN, "alice", "activity")).toBe(false);
    });
    it("the line is the channel's app, an app the person can be looking at, on a question that was up long enough", async () => {
        const { store, send, allow } = made();
        expect(await allow("wallet")).toMatchObject({ ok: false, why: "not-this-app" });
        expect(await allow("wallet", 1500, { channel: "dock/wallet" })).toMatchObject({ ok: false, why: "not-this-app" });
        expect(await send("signed-allow", { asked: { app: "activity", shown_ms: 1500 } })).toMatchObject({ ok: false, why: "not-a-line" });
        expect(await send("signed-allow", { app: "activity" })).toMatchObject({ ok: false, why: "not-a-line" });
        expect(await send("signed-allow", { app: "activity", asked: { app: "wallet", shown_ms: 1500 } })).toMatchObject({ ok: false, why: "not-a-line" });
        expect(await send("signed-allow", { app: "activity", asked: { app: "activity", shown_ms: "1500" } })).toMatchObject({ ok: false, why: "not-a-line" });
        expect(await allow("activity", SHOWN_AT_LEAST_MS - 1)).toMatchObject({ ok: false, why: "too-soon" });
        expect(await store.mayRead(CHAIN, "alice", "activity")).toBe(false);
        expect(await allow("activity", SHOWN_AT_LEAST_MS)).toMatchObject({ ok: true });
        // Taking back needs no open page of the app.
        const closed = made({ shows: () => false, pageApp: () => undefined });
        await closed.store.setReader(CHAIN, "alice", "activity", true);
        expect(await closed.allow()).toMatchObject({ ok: false, why: "not-this-app" });
        expect(await closed.send("signed-deny", { app: "activity" })).toMatchObject({ ok: true });
        expect(await closed.store.mayRead(CHAIN, "alice", "activity")).toBe(false);
    });
    it("ON THE CHANNEL OF A PAGE THE DOCK CARRIES: the answer to the question, for that page's app and no other", async () => {
        const { store, send, allow } = made({ shows: () => false });
        // "Not now", or closed with nothing pressed: the app has a line that says no.
        expect(await send("signed-deny", { app: "activity" }, { channel: PAGE })).toMatchObject({ ok: true });
        expect(await store.reader(CHAIN, "alice", "activity")).toMatchObject({ allowed: false });
        // Another app's line is not written on this page's channel.
        expect(await allow("wallet", 1500, { channel: PAGE })).toMatchObject({ ok: false, why: "not-this-app" });
        expect(await send("signed-deny", { app: "wallet" }, { channel: PAGE })).toMatchObject({ ok: false, why: "not-this-app" });
        expect(await store.reader(CHAIN, "alice", "wallet")).toBeUndefined();
        // "Allow", on a question that was up: the page IS the app the person is looking at.
        expect(await allow("activity", SHOWN_AT_LEAST_MS - 1, { channel: PAGE })).toMatchObject({ ok: false, why: "too-soon" });
        expect(await send("signed-allow", { app: "activity" }, { channel: PAGE })).toMatchObject({ ok: false, why: "not-a-line" });
        expect(await allow("activity", 1500, { channel: PAGE })).toMatchObject({ ok: true });
        expect(await store.mayRead(CHAIN, "alice", "activity")).toBe(true);
    });
    it("THE SWITCH IN THE DOCK'S SETTINGS, on `dock`: for an app that asked, with no page open; never for one that did not", async () => {
        const { store, send, allow } = made({ shows: () => false, pageApp: () => undefined });
        // An app that never asked has no switch: the settings cannot make one.
        expect(await allow("activity", 1500, { channel: "dock" })).toMatchObject({ ok: false, why: "not-asked" });
        expect(await send("signed-deny", { app: "activity" }, { channel: "dock" })).toMatchObject({ ok: false, why: "not-asked" });
        expect(await store.readers(CHAIN, "alice")).toEqual([]);
        // It asked and was told no: now it has one.
        await store.setReader(CHAIN, "alice", "activity", false);
        expect(await allow("activity", SHOWN_AT_LEAST_MS - 1, { channel: "dock" })).toMatchObject({ ok: false, why: "too-soon" });
        expect(await send("signed-allow", { app: "activity" }, { channel: "dock" })).toMatchObject({ ok: false, why: "not-a-line" });
        expect(await send("signed-allow", { asked: { app: "activity", shown_ms: 1500 } }, { channel: "dock" })).toMatchObject({ ok: false, why: "not-a-line" });
        expect(await allow("activity", 1500, { channel: "dock" })).toMatchObject({ ok: true });
        expect(await store.mayRead(CHAIN, "alice", "activity")).toBe(true);
        expect(await send("signed-deny", { app: "activity" }, { channel: "dock" })).toMatchObject({ ok: true });
        expect(await store.mayRead(CHAIN, "alice", "activity")).toBe(false);
        // Another account's line is not this one's switch.
        const bob = made({ user: async () => "bob", shows: () => false, pageApp: () => undefined });
        await bob.store.setReader(CHAIN, "alice", "activity", false);
        expect(await bob.allow("activity", 1500, { channel: "dock" })).toMatchObject({ ok: false, why: "not-asked" });
    });
    it("THE LIST, on `dock`: every app that asked, of who is signed in, with leave or without", async () => {
        const { store, send } = made();
        expect(await send("signed-list", {}, { channel: "dock" })).toEqual({ id: 1, ok: true, apps: [] });
        await store.setReader(CHAIN, "alice", "wallet", false);
        await store.setReader(CHAIN, "alice", "activity", true);
        await store.setReader(CHAIN, "bob", "teams", true);
        await store.setReader("beef", "alice", "mail", true);
        const said = await send("signed-list", {}, { channel: "dock" });
        expect(said.ok && said.apps?.map((a) => [a.app, a.allowed])).toEqual([["activity", true], ["wallet", false]]);
        expect(said.ok && said.apps?.every((a) => typeof a.at === "number" && Object.keys(a).sort().join() === "allowed,app,at")).toBe(true);
    });
    it("A LIVE LIST comes again, with the same id, after every change, until it is unwatched or another one is asked for", async () => {
        const { store, send, told, settle, dock, top } = made();
        const first = await send("signed-list", { live: true }, { channel: "dock" });
        expect(first).toEqual({ id: 1, ok: true, apps: [] });
        await store.setReader(CHAIN, "alice", "activity", false);
        await settle();
        await store.setReader(CHAIN, "alice", "activity", true);
        await settle();
        expect(told.map((t) => [t.id, t.ok && t.apps?.map((a) => [a.app, a.allowed])])).toEqual([[1, [["activity", false]]], [1, [["activity", true]]]]);
        // A list that is not live changes nothing of the live one; another live list takes its place.
        await send("signed-list", {}, { channel: "dock" });
        const second = await send("signed-list", { live: true }, { channel: "dock" });
        await store.setReader(CHAIN, "alice", "wallet", false);
        await settle();
        expect(told.map((t) => t.id)).toEqual([1, 1, second.id]);
        // Unwatched by another id: still live. By its own: over.
        expect(await send("signed-unwatch", {}, { channel: "dock" })).toMatchObject({ ok: true });
        await store.setReader(CHAIN, "alice", "wallet", true);
        await settle();
        expect(told.length).toBe(4);
        expect(await dock.answer({ origin: DOCK, source: top, data: { type: CLIENT_PLUGIN_REQUEST, channel: "dock", action: "signed-unwatch", id: second.id } as never }, () => undefined)).toMatchObject({ ok: true });
        await store.setReader(CHAIN, "alice", "wallet", false);
        await settle();
        expect(told.length).toBe(4);
        // And the frame going ends a live list.
        await send("signed-list", { live: true }, { channel: "dock" });
        dock.stop();
        await store.setReader(CHAIN, "alice", "wallet", true);
        await settle();
        expect(told.length).toBe(4);
    });
    it("a store that cannot be used is `unavailable`", async () => {
        const { allow, send } = made({
            store: async () => {
                throw new Error("blocked");
            },
        });
        expect(await allow()).toMatchObject({ ok: false, why: "unavailable" });
        expect(await send("signed-list", {}, { channel: "dock" })).toMatchObject({ ok: false, why: "unavailable" });
    });
});

describe("the space the records use, and the two settings", () => {
    it("are asked for with the same request, by the same page as a reading: `space: true`, or `keep` with how many days and how many bytes", () => {
        expect(signedWhose("activity", own, "alice", ask({ space: true }))).toEqual({ ok: true, account: "alice", app: "activity", query: { space: true } });
        expect(signedWhose("activity", own, "alice", ask({ keep: { keepDays: 30, quota: 0 } }))).toEqual({ ok: true, account: "alice", app: "activity", query: { keep: { keepDays: 30, quota: 0 } } });
        // (Nothing but the two numbers is taken from what the page sent.)
        expect(signedWhose("activity", own, "alice", ask({ keep: { keepDays: 1, quota: 2, account: "bob", app: "wallet" } }))).toEqual({ ok: true, account: "alice", app: "activity", query: { keep: { keepDays: 1, quota: 2 } } });
        for (const bad of [{ space: false }, { space: 1 }, { space: "yes" }, { keep: null }, { keep: 5 }, { keep: {} }, { keep: { keepDays: 1 } }, { keep: { quota: 1 } }, { keep: { keepDays: -1, quota: 0 } }, { keep: { keepDays: 0, quota: 1.5 } }, { keep: { keepDays: "7", quota: 0 } }, { keep: { keepDays: 0, quota: NaN } }])
            expect(signedWhose("activity", own, "alice", ask(bad as Partial<SignedRequest>)), JSON.stringify(bad)).toMatchObject({ ok: false, code: "refused" });
        // Whose it is, is decided as for a reading: not another account's, not in a role, not the terminal's, not another app's channel.
        for (const more of [{ space: true }, { keep: { keepDays: 1, quota: 1 } }] as Partial<SignedRequest>[]) {
            expect(signedWhose("activity", own, "alice", ask({ as: "bob", ...more }))).toMatchObject({ ok: false, code: "another-account" });
            expect(signedWhose("activity", own, "alice", ask(more), "team")).toMatchObject({ ok: false, code: "refused" });
            expect(signedWhose("shell", { app: "activity", shell: "shell" }, "alice", ask(more))).toMatchObject({ ok: false, code: "refused" });
            expect(signedWhose("wallet", { app: "activity" }, "alice", ask(more))).toMatchObject({ ok: false, code: "refused" });
        }
    });
    it("`space` and `keep` are marks of the page library's request: true or absent; two numbers or absent", () => {
        const sent = (more: object) => isClientPluginRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "c", action: "signed", id: 1, as: "alice", ...more });
        expect([sent({ space: true }), sent({ keep: { keepDays: 30, quota: 0 } })]).toEqual([true, true]);
        for (const bad of [{ space: false }, { space: 1 }, { keep: null }, { keep: 5 }, { keep: { keepDays: 1 } }, { keep: { quota: 1 } }, { keep: { keepDays: "1", quota: 1 } }]) expect(sent(bad), JSON.stringify(bad)).toBe(false);
    });

    const made = async (kept: boolean | undefined | (() => Promise<boolean | undefined>)) => {
        const store = memorySigned();
        for (const at of [10, 20]) await store.put(CHAIN, row(at));
        await store.put(CHAIN, row(30, "bob"));
        let folded = 0;
        const space = (app = "activity", user = "alice") => spaceSigned({ account: user, app }, { chain: async () => CHAIN, store: async () => store, fold: async () => void ++folded, kept: typeof kept === "function" ? kept : async () => kept });
        return { store, space, folded: () => folded };
    };
    it("AN APP WITH NO LEAVE LEARNS NOTHING FROM IT, in a reading's own words: one that never asked, and one the person said no to; and nothing is folded for it", async () => {
        const { store, space, folded } = await made(false);
        await store.setReader(CHAIN, "alice", "wallet", false);
        for (const app of ["activity", "wallet"]) expect(await space(app), app).toEqual({ ok: false, code: "no-leave", message: NO_LEAVE });
        expect(folded()).toBe(0);
    });
    it("with leave: that account's count on this network, after what was noted is folded; the settings that hold where the person set none; the most the space may be set to; and what is said of the storage", async () => {
        const { store, space, folded } = await made(false);
        await store.setReader(CHAIN, "alice", "activity", true);
        const rows = 2 * weightOf(row(10));
        // (Both rows are of one transaction: one line.)
        expect(await space()).toEqual({ ok: true, space: { bytes: rows + LINE_BYTES, rowBytes: rows, whole: 2, pruned: 0, remembered: 0, lines: 1, oldest: 10, keepDays: 0, quota: TAB_QUOTA, ceiling: TAB_CEILING, kept: false } });
        expect(folded()).toBe(1);
        // The person's own settings, once set, are the ones said.
        await store.setKeep(CHAIN, "alice", { keepDays: 90, quota: 4096 });
        expect(await space()).toMatchObject({ ok: true, space: { keepDays: 90, quota: 4096, ceiling: TAB_CEILING } });
        // The leave is that app's and that account's.
        expect(await space("activity", "bob")).toMatchObject({ ok: false, code: "no-leave" });
    });
    it("WHERE EVERYTHING IS KEPT no limit of space holds and there is no most; where NOBODY SAID whether the storage is kept, the tab's limits hold and nothing is said of it: not that it may be cleared", async () => {
        const count = { bytes: 0, rowBytes: 0, whole: 0, pruned: 0, remembered: 0, lines: 0, oldest: 0 };
        expect(spaceWire(count, true)).toEqual({ ...count, keepDays: 0, quota: 0, ceiling: 0, kept: true });
        expect(spaceWire(count, false)).toEqual({ ...count, keepDays: 0, quota: TAB_QUOTA, ceiling: TAB_CEILING, kept: false });
        const unsaid = spaceWire(count, undefined);
        expect(unsaid).toEqual({ ...count, keepDays: 0, quota: TAB_QUOTA, ceiling: TAB_CEILING });
        expect("kept" in unsaid).toBe(false);
        // (The person's settings are theirs wherever they are; the most is still the place's.)
        expect(spaceWire({ ...count, keep: { keepDays: 7, quota: 9 } }, true)).toEqual({ ...count, keepDays: 7, quota: 9, ceiling: 0, kept: true });
        // Asking whether it is kept fails: as nobody having said.
        const { store, space } = await made(() => Promise.reject(new Error("no")));
        await store.setReader(CHAIN, "alice", "activity", true);
        const said = await space();
        expect(said).toMatchObject({ ok: true, space: { quota: TAB_QUOTA, ceiling: TAB_CEILING } });
        expect(said.ok && "kept" in said.space).toBe(false);
    });
    it("a store that cannot be read is `unavailable`; a fold that fails does not stop it", async () => {
        const store = memorySigned();
        await store.setReader(CHAIN, "alice", "activity", true);
        const deps = { chain: async () => CHAIN, store: async () => store, fold: () => Promise.reject(new Error("no")), kept: async () => true };
        expect(await spaceSigned({ account: "alice", app: "activity" }, deps)).toMatchObject({ ok: true, space: { whole: 0, kept: true } });
        const failing = await spaceSigned(
            { account: "alice", app: "activity" },
            {
                ...deps,
                store: async () => {
                    throw new Error("blocked");
                },
            },
        );
        expect(failing).toMatchObject({ ok: false, code: "unavailable" });
    });
});

describe("the dock answers a question about the settings", () => {
    const PAGE = "activity:1:main";
    const made = (over: Partial<DockSignedDeps> = {}) => {
        const top = { name: "top" };
        const answered: unknown[][] = [];
        const dock = dockSigneds({
            mine: MINE,
            frame: { parent: top, top },
            user: async () => "alice",
            chain: async () => CHAIN,
            store: async () => memorySigned(),
            shows: () => true,
            pageApp: (origin, source, channel) => (origin === DOCK && source === top && channel === PAGE ? "activity" : undefined),
            // (Question 7 is up on that page's channel, for alice.)
            keepAnswer: (...said) => (answered.push(said), said[2] === 7 && said[3] === "alice"),
            ...over,
        });
        let last = 0;
        const send = (action: string, rest: object = {}, from: { origin?: string; source?: unknown; channel?: string } = {}) =>
            dock.answer({ origin: from.origin ?? DOCK, source: "source" in from ? from.source : top, data: { type: CLIENT_PLUGIN_REQUEST, channel: from.channel ?? PAGE, action, id: ++last, ...rest } as never }, () => undefined);
        return { send, answered };
    };

    it("the two are the dock's own messages, and neither is a request of the page library's", () => {
        for (const action of ["signed-keep-yes", "signed-keep-no"]) {
            const m = { type: CLIENT_PLUGIN_REQUEST, channel: PAGE, action, id: 1, ask: 7 };
            expect([isDockSignedRequest(m), isClientPluginRequest(m)], action).toEqual([true, false]);
        }
    });
    it("YES, where the question was on the screen long enough, and NO, are handed on with the question's number, the channel and who is signed in; `not-asked` where no such question is up", async () => {
        const { send, answered } = made();
        expect(await send("signed-keep-yes", { ask: 7, shown_ms: SHOWN_AT_LEAST_MS })).toMatchObject({ ok: true });
        expect(await send("signed-keep-no", { ask: 7 })).toMatchObject({ ok: true });
        expect(await send("signed-keep-yes", { ask: 8, shown_ms: 5000 })).toMatchObject({ ok: false, why: "not-asked" });
        expect(answered).toEqual([
            [DOCK, PAGE, 7, "alice", true],
            [DOCK, PAGE, 7, "alice", false],
            [DOCK, PAGE, 8, "alice", true],
        ]);
    });
    it("a yes the person could not have read is `too-soon`; one that names no question, or no time, is `not-a-line`; and none of them is handed on", async () => {
        const { send, answered } = made();
        expect(await send("signed-keep-yes", { ask: 7, shown_ms: SHOWN_AT_LEAST_MS - 1 })).toMatchObject({ ok: false, why: "too-soon" });
        for (const bad of [{ ask: 7 }, { ask: 7, shown_ms: "5000" }, { ask: 7, shown_ms: NaN }, { shown_ms: 5000 }, { ask: "7", shown_ms: 5000 }]) expect(await send("signed-keep-yes", bad), JSON.stringify(bad)).toMatchObject({ ok: false, why: "not-a-line" });
        expect(await send("signed-keep-no", {})).toMatchObject({ ok: false, why: "not-a-line" });
        expect(answered).toEqual([]);
    });
    it("ONLY FROM THE DOCK'S TOP PAGE, ON THE CHANNEL OF A PAGE IT CARRIES, WITH SOMEBODY SIGNED IN: any other is refused and nothing is handed on", async () => {
        const { send, answered } = made();
        const yes = { ask: 7, shown_ms: 5000 };
        expect(await send("signed-keep-yes", yes, { origin: "https://wallet.net.example" })).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await send("signed-keep-yes", yes, { source: { name: "a frame" } })).toMatchObject({ ok: false, why: "not-the-dock" });
        // (Not on the dock's own channels: the question was put on a page's.)
        for (const channel of ["dock", "dock/activity", "wallet:1:main"]) {
            expect(await send("signed-keep-yes", yes, { channel }), channel).toMatchObject({ ok: false, why: "not-the-dock" });
            expect(await send("signed-keep-no", { ask: 7 }, { channel }), channel).toMatchObject({ ok: false, why: "not-the-dock" });
        }
        expect(answered).toEqual([]);
        const nobody = made({ user: async () => "" });
        expect(await nobody.send("signed-keep-yes", yes)).toMatchObject({ ok: false, why: "not-signed-in" });
        expect(nobody.answered).toEqual([]);
        const failing = made({ user: () => Promise.reject(new Error("no")) });
        expect(await failing.send("signed-keep-no", { ask: 7 })).toMatchObject({ ok: false, why: "unavailable" });
    });
});
