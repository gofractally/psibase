// @vitest-environment node
// WHO MAY READ THE PERSON'S LOG (signed-reader.ts) AND WHO GIVES THE LEAVE (signed-dock.ts): an app reads nothing
// until the dock's top page, on the person's answer, writes its leave; then it reads the rows of the account its
// page is signed in as, on this network, and no other.
import { describe, expect, it, vi } from "vitest";

import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";

import { type DockSignedAnswer, type DockSignedDeps, SHOWN_AT_LEAST_MS, dockSignedMessage, dockSigneds, isDockSignedRequest } from "./signed-dock";
import { answerOf } from "./signed-log";
import { NO_LEAVE, type SignedRequest, ownOf, ownRows, readSigned, signedWhose, wireOf } from "./signed-reader";
import { type SignedRow, memorySigned } from "./signed-rows";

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
    it("an account named `cli` is an app like any other: its own page reads its own app's rows, and no other app's", () => {
        expect(signedWhose("cli", { app: "cli" }, "alice", ask())).toEqual({ ok: true, account: "alice", app: "cli", query: { rows: true } });
        expect(signedWhose("cli", { app: "activity" }, "alice", ask())).toEqual({ ok: false, code: "refused", message: "this page is not that app's" });
    });
    it("nothing is read in a role", () => {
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
            return readSigned(whose, deps);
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
    it("one row by its time and name comes with its bytes; one that is not there is no row", async () => {
        const { store, read } = await made();
        await store.setReader(CHAIN, "alice", "activity", true);
        const one = await read({ at: 20, name: "aa00000020" });
        expect(one.ok && one.rows).toHaveLength(1);
        expect(one.ok && one.rows[0].bytes).toBe("0102ff");
        expect(await read({ at: 25, name: "aa00000025" })).toEqual({ ok: true, rows: [], more: false });
    });
    it("a row says what the node's answer comes to, and whether the node named another transaction", () => {
        const inBlock = wireOf(row(1, "alice", { answer: answerOf(200, JSON.stringify({ level: "block", outcome: "ok", id: "ab".repeat(32), block: { number: 7, id: "cd".repeat(32) } }), 2) }), false);
        expect(inBlock).toMatchObject({ state: "in-block", differs: false });
        const other = wireOf(row(1, "alice", { answer: answerOf(200, JSON.stringify({ level: "block", outcome: "ok", id: "ef".repeat(32), block: { number: 7, id: "cd".repeat(32) } }), 2) }), false);
        expect(other.differs).toBe(true);
        expect(wireOf(row(1), false).state).toBe("sent");
    });
    it("a store that cannot be read is `unavailable`; a fold that fails does not stop the reading", async () => {
        const { store, read } = await made();
        await store.setReader(CHAIN, "alice", "activity", true);
        const whose = signedWhose("activity", own, "alice", ask());
        if (!whose.ok) throw new Error("refused");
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

describe("what leaves of a row: the members named, and of a proof what is proven, never the proof", () => {
    /** A member no list names: on the row, and on everything the row holds. */
    const more = <T extends object>(value: T): T => ({ ...value, later: "a member no list names" });
    const id = "ab".repeat(32);
    const block = { number: 379, id: "9a".repeat(32) };
    /** What stands for a proof's bytes here: the door reads none of them, and any bytes are bytes that must not leave. */
    const packed = () => Uint8Array.from({ length: 48 }, (_, i) => i);
    /** A row with every member a row can have, a proof among them, and the unnamed member everywhere. */
    const full = (): SignedRow =>
        more(
            row(7, "alice", {
                shell: "home",
                as: "team",
                unread: "why they could not be read",
                background: true,
                words: "the app's words",
                actions: [more({ sender: "alice", service: "tokens", method: "credit", size: 12 })],
                tapos: more({ expiration: 9, flags: 2, refBlockIndex: 1, claimBudget: 0x2abc }),
                answer: more({ at: 8, status: 200, level: "block", outcome: "ok", id, block: more({ number: 7, id: "cd".repeat(32) }), error: "words", cause: "service", action: more({ index: 0, service: "tokens", method: "credit" }) }),
                proof: more({ packed: packed(), block: more(block), at: 5000, final: true as const }),
                proofRefused: more({ step: "trxHash", why: "it did not check", at: 6000 }),
                proofUnchecked: more({ why: "it was not checked", at: 7000 }),
                withdrawn: [more({ number: 3, id: "ef".repeat(32), at: 4000 })],
                unplaced: more({ was: "ef".repeat(32), named: more({ number: 3, id: "dd".repeat(32) }), at: 8000 }),
            }),
        );
    /** Where bytes are in a value, as paths: a proof's bytes are bytes wherever they hide. */
    const bytesIn = (value: unknown, at = ""): string[] =>
        ArrayBuffer.isView(value) || value instanceof ArrayBuffer ? [at] : value && typeof value === "object" ? Object.entries(value).flatMap(([key, held]) => bytesIn(held, at ? `${at}.${key}` : key)) : [];
    const NAMED = ["account", "actionCount", "actions", "answer", "app", "as", "at", "background", "bytes", "claims", "differs", "id", "name", "path", "proofs", "proven", "shell", "size", "state", "tapos", "to", "unchecked", "unplaced", "unread", "withdrawn", "words"];

    it("A ROW GIVEN A MEMBER THE LIST DOES NOT NAME DOES NOT PASS IT ON: what leaves is the named members, and not `v`, `proof`, `proofRefused`, `proofUnchecked`", () => {
        expect(Object.keys(wireOf(full(), true)).sort()).toEqual(NAMED);
    });
    it("no bytes leave but the transaction's own, as hex, on the one row asked for: a proof's bytes are nowhere in what leaves", () => {
        expect([bytesIn(wireOf(full(), true)), bytesIn(wireOf(full(), false))]).toEqual([[], []]);
    });
    it("nor does what a row holds pass on a member that is not named: the node's word, the actions, the reference block, the withdrawn blocks, what is proven", () => {
        expect(wireOf(full(), true)).toStrictEqual({
            name: "aa00000007",
            at: 7,
            path: "plugin",
            app: "wallet",
            shell: "home",
            account: "alice",
            as: "team",
            to: "https://transact.net.example",
            id,
            actions: [{ sender: "alice", service: "tokens", method: "credit", size: 12 }],
            actionCount: 1,
            tapos: { expiration: 9, flags: 2, refBlockIndex: 1, claimBudget: 0x2abc },
            claims: 1,
            proofs: 1,
            size: 3,
            unread: "why they could not be read",
            background: true,
            words: "the app's words",
            answer: { at: 8, status: 200, level: "block", outcome: "ok", id, block: { number: 7, id: "cd".repeat(32) }, error: "words", cause: "service", action: { index: 0, service: "tokens", method: "credit" } },
            state: "in-block",
            differs: false,
            proven: { is: "proven", block, at: 5000, final: true },
            unchecked: { why: "it was not checked", at: 7000 },
            withdrawn: [{ number: 3, id: "ef".repeat(32), at: 4000 }],
            unplaced: { was: "ef".repeat(32), named: { number: 3, id: "dd".repeat(32) }, at: 8000 },
            bytes: "0102ff",
        });
    });
    it("a row of which nothing is proven leaves with no word of proofs; one whose proof did not check says so, with the step and why", () => {
        expect(Object.keys(wireOf(row(1), false)).sort()).toEqual(["account", "actionCount", "actions", "app", "at", "claims", "differs", "id", "name", "path", "proofs", "size", "state", "to"]);
        expect(wireOf(row(1, "alice", { proofRefused: { step: "trxHash", why: "it did not check", at: 6000 } }), false).proven).toStrictEqual({ is: "refused", step: "trxHash", why: "it did not check", at: 6000 });
    });
    it("AN APP WITH LEAVE reads that a row is proven, in the list and for the one row, and is handed no proof", async () => {
        const store = memorySigned();
        await store.put(CHAIN, full());
        await store.setReader(CHAIN, "alice", "activity", true);
        const whose = (request: Partial<SignedRequest>) => {
            const of = signedWhose("activity", own, "alice", ask(request));
            if (!of.ok) throw new Error(of.message);
            return of;
        };
        const deps = { chain: async () => CHAIN, store: async () => store, fold: async () => undefined };
        const said = [await readSigned(whose({}), deps), await readSigned(whose({ at: 7, name: "aa00000007" }), deps)];
        expect(said.map((one) => one.ok && one.rows.map((r) => [r.proven?.is, "proof" in r, bytesIn(r)]))).toEqual([[["proven", false, []]], [["proven", false, []]]]);
    });
    it("THE RECORD OF ASKING NEVER LEAVES: when a node was last asked about a row, and how often to no end, is in no row handed out, to an app or in the frame; and it stays in the store", async () => {
        const store = memorySigned();
        await store.put(CHAIN, { ...full(), asked: { at: 9000, times: 3 } });
        await store.setReader(CHAIN, "alice", "activity", true);
        const whose = (request: Partial<SignedRequest>) => {
            const of = signedWhose("activity", own, "alice", ask(request));
            if (!of.ok) throw new Error(of.message);
            return of;
        };
        const deps = { chain: async () => CHAIN, store: async () => store, fold: async () => undefined };
        const said = [await readSigned(whose({}), deps), await readSigned(whose({ at: 7, name: "aa00000007" }), deps)];
        expect(said.map((one) => one.ok && one.rows.map((r) => [r.at, "asked" in r]))).toEqual([[[7, false]], [[7, false]]]);
        expect((await ownRows(store, CHAIN, "alice")).map((r) => [r.at, "asked" in r])).toEqual([[7, false]]);
        expect((await store.get(CHAIN, "alice", 7, "aa00000007"))?.asked).toStrictEqual({ at: 9000, times: 3 });
    });
    it("a developer's and a test's own reading in the frame is the same row with the transaction's bytes as they are kept, and no other bytes", async () => {
        const store = memorySigned();
        await store.put(CHAIN, full());
        await store.put(CHAIN, row(3, "alice", { bytes: undefined }));
        const rows = await ownRows(store, CHAIN, "alice");
        expect(rows.map((r) => [r.at, r.bytes, bytesIn(r), r.proven?.is, "proof" in r])).toEqual([
            [7, Uint8Array.of(1, 2, 255), ["bytes"], "proven", false],
            [3, undefined, [], undefined, false],
        ]);
        expect("bytes" in ownOf(row(3, "alice", { bytes: undefined }))).toBe(false);
    });
    it("reading a row loads nothing that reads a transaction: neither the rows' file, nor the check, nor psio, nor the hash library", async () => {
        const loaded: string[] = [];
        const watched = { "./signed-rows": "the rows", "./inclusion-proof": "the check", "@noble/hashes/sha256": "the hash library", "../../../../../../external/psio/js/src/index": "psio" };
        for (const [path, name] of Object.entries(watched))
            vi.doMock(path, async (original) => {
                loaded.push(name);
                return await original();
            });
        vi.resetModules();
        try {
            const reader = await import("./signed-reader");
            expect({ proven: reader.wireOf(full(), false).proven?.is, loaded }).toEqual({ proven: "proven", loaded: [] });
        } finally {
            for (const path of Object.keys(watched)) vi.doUnmock(path);
            vi.resetModules();
        }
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
