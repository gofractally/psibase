// @vitest-environment node
// WHAT THE PERSON WAS NOT TOLD OF (signed-dock.ts `signed-missed`, `signed-told`; signed-rows.ts `missed`, `told`).
// A transaction applied as the person that this browser did not send is posted to the dock once, and only where the
// dock's top page is open then. The row is kept either way. The dock asks for those it has not said the person was
// told of, and says so when they were shown: one found while the dock was closed is not lost, and one that was
// shown is not listed again.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

import { CLIENT_HOST_ANSWERS, CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";

import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import { type DockSignedAnswer, type DockSignedDeps, MOST_MISSED, MOST_TOLD, SIGNED_READER_APP, dockSigneds, isDockSignedRequest } from "./signed-dock";
import { isApp } from "./signed-rows";
import { type SignedRow, type SignedStore, idbSigned, memorySigned } from "./signed-rows";

const MINE = "https://supervisor.net.example";
const DOCK = "https://home.net.example";
const CHAIN = "c0ffee";
const idOf = (n: number) => n.toString(16).padStart(2, "0").repeat(32);
/** A row this browser sent, with the transaction id `id`. */
const sent = (at: number, id: string, account = "alice"): SignedRow => ({ v: 1, name: `aa${String(at).padStart(8, "0")}`, at, path: "plugin", app: "wallet", account, to: "https://transact.net.example", id, actions: [], actionCount: 0, claims: 1, proofs: 1, size: 3 });

const stores: [string, () => SignedStore][] = [
    ["the browser's database", () => idbSigned(fakeIndexedDb().idb, () => undefined)],
    ["the store in memory", () => memorySigned()],
];

describe("the rows of what this browser did not send, that nobody said the person was told of", () => {
    // (Node has no IDBKeyRange: the fake's.)
    beforeAll(() => void vi.stubGlobal("IDBKeyRange", fakeKeyRange));
    afterAll(() => void vi.unstubAllGlobals());
    for (const [where, make] of stores)
        it(`${where}: listed newest first until told; a row this browser sent is never one of them, nor marked`, async () => {
            const store = make();
            await store.put(CHAIN, sent(1000, idOf(1)));
            await store.sawApplied(CHAIN, "alice", idOf(1), { block: 5, at: 1100 }, true);
            expect(await store.sawApplied(CHAIN, "alice", idOf(2), { block: 6, at: 2000 }, true)).toBe("inserted");
            expect(await store.sawApplied(CHAIN, "alice", idOf(3), { block: 7, at: 3000 }, true)).toBe("inserted");
            expect(await store.sawApplied(CHAIN, "bob", idOf(4), { block: 8, at: 4000 }, true)).toBe("inserted");
            const first = await store.missed(CHAIN, "alice", 10);
            expect(first.more).toBe(false);
            expect(first.rows.map((row) => [row.id, row.applied?.block, row.at, row.name, row.told])).toEqual([
                [idOf(3), 7, 3000, idOf(3).slice(0, 24), undefined],
                [idOf(2), 6, 2000, idOf(2).slice(0, 24), undefined],
            ]);
            // Told of one (and of one this browser sent, and of one there is no row for: neither is marked).
            expect(await store.told(CHAIN, "alice", [idOf(3), idOf(1), idOf(9), idOf(3)], 5000)).toBe(1);
            expect((await store.missed(CHAIN, "alice", 10)).rows.map((row) => row.id)).toEqual([idOf(2)]);
            expect((await store.list(CHAIN, "alice")).map((row) => [row.id, row.path, row.told])).toEqual([
                [idOf(3), "elsewhere", 5000],
                [idOf(2), "elsewhere", undefined],
                [idOf(1), "plugin", undefined],
            ]);
            // Said again, nothing changes: the time it was first said is kept.
            expect(await store.told(CHAIN, "alice", [idOf(3)], 6000)).toBe(0);
            expect((await store.get(CHAIN, "alice", 3000, idOf(3).slice(0, 24)))?.told).toBe(5000);
            // The chain's event heard again, of another block: it is still told.
            expect(await store.sawApplied(CHAIN, "alice", idOf(3), { block: 9, at: 7000 }, true)).toBe("elsewhere");
            expect((await store.get(CHAIN, "alice", 3000, idOf(3).slice(0, 24)))?.told).toBe(5000);
            // Another account's are its own.
            expect(await store.told(CHAIN, "alice", [idOf(4)], 5000)).toBe(0);
            expect((await store.missed(CHAIN, "bob", 10)).rows.map((row) => row.id)).toEqual([idOf(4)]);
        });
    for (const [where, make] of stores)
        it(`${where}: no more than was asked for, and it says there are others`, async () => {
            const store = make();
            for (let n = 1; n <= 4; ++n) await store.sawApplied(CHAIN, "alice", idOf(n), { block: n, at: 1000 * n }, true);
            const some = await store.missed(CHAIN, "alice", 3);
            expect(some.rows.map((row) => row.id)).toEqual([idOf(4), idOf(3), idOf(2)]);
            expect(some.more).toBe(true);
            expect((await store.missed(CHAIN, "alice", 4)).more).toBe(false);
        });
    for (const [where, make] of stores)
        it(`${where}: an account whose name is too long for its number, by its name or by its number's text`, async () => {
            const store = make();
            const long = "a-very-long-account-name";
            const text = accountName(accountNumber(long));
            await store.sawApplied(CHAIN, long, idOf(1), { block: 5, at: 1000 }, true);
            expect((await store.missed(CHAIN, text, 10)).rows.map((row) => [row.id, row.account])).toEqual([[idOf(1), text]]);
            expect(await store.told(CHAIN, text, [idOf(1)], 2000)).toBe(1);
            expect((await store.missed(CHAIN, long, 10)).rows).toEqual([]);
        });
});

describe("the dock asks what the person was not told of, and says when they were", () => {
    const made = (over: Partial<DockSignedDeps> = {}) => {
        const top = { name: "top" };
        const store = memorySigned();
        const deps: DockSignedDeps = { mine: MINE, frame: { parent: top, top }, user: async () => "alice", chain: async () => CHAIN, store: async () => store, shows: () => false, pageApp: () => undefined, ...over };
        const dock = dockSigneds(deps);
        let last = 0;
        const send = (action: string, rest: object = {}, from: { origin?: string; source?: unknown; channel?: string } = {}): Promise<DockSignedAnswer> =>
            dock.answer({ origin: from.origin ?? DOCK, source: "source" in from ? from.source : top, data: { type: CLIENT_PLUGIN_REQUEST, channel: from.channel ?? "dock", action, id: ++last, ...rest } as never }, () => undefined);
        return { top, store, send };
    };

    it("the two are the dock's own messages, none is a request of the page library's, and the frame says it has them", () => {
        for (const action of ["signed-missed", "signed-told"]) {
            const m = { type: CLIENT_PLUGIN_REQUEST, channel: "dock", action, id: 1 };
            expect(isDockSignedRequest(m)).toBe(true);
            expect(isClientPluginRequest(m)).toBe(false);
        }
        expect(CLIENT_HOST_ANSWERS).toContain("signed-elsewhere");
    });
    it("THE APP FOR THE RECORD is named by the frame in its ready message, beside what it answers: the dock's own code names no app", () => {
        expect(SIGNED_READER_APP).toBe("activity");
        expect(isApp(SIGNED_READER_APP)).toBe(true);
        // (The entry posts the message as it loads: read where it is written, as signed-sites.test.ts reads the senders.)
        const entry = readFileSync(fileURLToPath(new URL("../host-entry.ts", import.meta.url)), "utf8");
        expect(entry).toMatch(/postMessage\(\{ type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL, answers: \[\.\.\.CLIENT_HOST_ANSWERS\], signedReader: SIGNED_READER_APP \}, "\*"\)/);
    });
    it("ON `dock`, TO THE DOCK'S TOP PAGE: the id, the block and the row's place of each; told, it is not listed again", async () => {
        const { store, send } = made();
        await store.put(CHAIN, sent(500, idOf(7)));
        await store.sawApplied(CHAIN, "alice", idOf(1), { block: 5, at: 1000 }, true);
        await store.sawApplied(CHAIN, "alice", idOf(2), { block: 6, at: 2000 }, true);
        await store.sawApplied(CHAIN, "bob", idOf(3), { block: 7, at: 3000 }, true);
        expect(await send("signed-missed")).toEqual({
            id: 1,
            ok: true,
            missed: [
                { id: idOf(2), block: 6, at: 2000, name: idOf(2).slice(0, 24) },
                { id: idOf(1), block: 5, at: 1000, name: idOf(1).slice(0, 24) },
            ],
            more: false,
        });
        // (The row's place is what one row is read by.)
        expect((await store.get(CHAIN, "alice", 2000, idOf(2).slice(0, 24)))?.id).toBe(idOf(2));
        expect(await send("signed-told", { ids: [idOf(2)] })).toEqual({ id: 2, ok: true });
        expect(await send("signed-missed")).toEqual({ id: 3, ok: true, missed: [{ id: idOf(1), block: 5, at: 1000, name: idOf(1).slice(0, 24) }], more: false });
        // An id of a row this browser sent, of another account's row, of no row: answered the same, and nothing is marked.
        expect(await send("signed-told", { ids: [idOf(7), idOf(3), idOf(9)] })).toEqual({ id: 4, ok: true });
        expect((await store.list(CHAIN, "alice")).filter((row) => row.told !== undefined).map((row) => row.id)).toEqual([idOf(2)]);
        expect((await store.missed(CHAIN, "bob", 10)).rows.map((row) => row.id)).toEqual([idOf(3)]);
    });
    it(`at most ${MOST_MISSED} are listed at a time, and it says there are others`, async () => {
        const { store, send } = made();
        for (let n = 1; n <= MOST_MISSED + 1; ++n) await store.sawApplied(CHAIN, "alice", idOf(n), { block: n, at: 1000 + n }, true);
        const said = await send("signed-missed");
        expect(said.ok && said.missed?.length).toBe(MOST_MISSED);
        expect(said.ok && said.more).toBe(true);
        expect(said.ok && said.missed?.[0]?.id).toBe(idOf(MOST_MISSED + 1));
    });
    it("NOBODY BUT THE DOCK'S TOP PAGE, ON ITS OWN CHANNEL: another origin, another window, a framed dock, an app's channel, a page's channel", async () => {
        const { top, store, send } = made({ pageApp: () => "activity", shows: () => true });
        await store.sawApplied(CHAIN, "alice", idOf(1), { block: 5, at: 1000 }, true);
        const no = { ok: false, why: "not-the-dock" };
        for (const action of ["signed-missed", "signed-told"]) {
            const rest = action === "signed-told" ? { ids: [idOf(1)] } : {};
            expect(await send(action, rest, { origin: "https://activity.net.example" })).toMatchObject(no);
            expect(await send(action, rest, { origin: "https://home.other.example" })).toMatchObject(no);
            expect(await send(action, rest, { source: { name: "another window" } })).toMatchObject(no);
            expect(await send(action, rest, { source: null })).toMatchObject(no);
            expect(await send(action, rest, { channel: "dock/activity" })).toMatchObject(no);
            expect(await send(action, rest, { channel: "activity:1:main" })).toMatchObject(no);
        }
        // (A dock that is itself framed is not the top.)
        const framed = made({ frame: { parent: top, top: { name: "above" } } });
        expect(await framed.send("signed-missed", {}, { source: top })).toMatchObject(no);
        // Nothing was marked by any of them.
        expect((await store.missed(CHAIN, "alice", 10)).rows.map((row) => row.id)).toEqual([idOf(1)]);
    });
    it("nobody signed in: refused; what is listed and marked is the signed-in account's and no other's", async () => {
        const nobody = made({ user: async () => "" });
        expect(await nobody.send("signed-missed")).toMatchObject({ ok: false, why: "not-signed-in" });
        expect(await nobody.send("signed-told", { ids: [idOf(1)] })).toMatchObject({ ok: false, why: "not-signed-in" });
        const bob = made({ user: async () => "bob" });
        await bob.store.sawApplied(CHAIN, "alice", idOf(1), { block: 5, at: 1000 }, true);
        expect(await bob.send("signed-missed")).toMatchObject({ ok: true, missed: [] });
        expect(await bob.send("signed-told", { ids: [idOf(1)] })).toMatchObject({ ok: true });
        expect((await bob.store.missed(CHAIN, "alice", 10)).rows.map((row) => row.id)).toEqual([idOf(1)]);
    });
    it(`what is said to be told is a list of ids, ${MOST_TOLD} at the most: anything else is refused and nothing is marked`, async () => {
        const { store, send } = made();
        await store.sawApplied(CHAIN, "alice", idOf(1), { block: 5, at: 1000 }, true);
        const no = { ok: false, why: "not-a-line" };
        expect(await send("signed-told")).toMatchObject(no);
        expect(await send("signed-told", { ids: idOf(1) })).toMatchObject(no);
        expect(await send("signed-told", { ids: [idOf(1), 7] })).toMatchObject(no);
        expect(await send("signed-told", { ids: [idOf(1), idOf(0xab).toUpperCase()] })).toMatchObject(no);
        expect(await send("signed-told", { ids: [idOf(1), idOf(1).slice(2)] })).toMatchObject(no);
        expect(await send("signed-told", { ids: Array.from({ length: MOST_TOLD + 1 }, () => idOf(1)) })).toMatchObject(no);
        expect((await store.missed(CHAIN, "alice", 10)).rows.map((row) => row.id)).toEqual([idOf(1)]);
        // As many as may be named, and none at all, are taken.
        expect(await send("signed-told", { ids: [] })).toMatchObject({ ok: true });
        expect(await send("signed-told", { ids: Array.from({ length: MOST_TOLD }, () => idOf(1)) })).toMatchObject({ ok: true });
        expect((await store.missed(CHAIN, "alice", 10)).rows).toEqual([]);
    });
    it("a store that cannot be used is `unavailable`", async () => {
        const broken = made({
            store: async () => {
                throw new Error("the browser refused the storage");
            },
        });
        expect(await broken.send("signed-missed")).toMatchObject({ ok: false, why: "unavailable" });
        expect(await broken.send("signed-told", { ids: [idOf(1)] })).toMatchObject({ ok: false, why: "unavailable" });
    });
});
