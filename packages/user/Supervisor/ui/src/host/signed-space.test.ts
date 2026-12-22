// @vitest-environment node
// HOW LONG THE LOG KEEPS A TRANSACTION AND HOW MUCH SPACE IT MAY USE (signed-rows.ts): the person's two settings, the
// running count they are held against, what they remove and in which order, and what is remembered of every
// transaction whatever they say. Each case runs on the browser's database (the tests' own: idb-fake.ts) and on the
// store in memory: the two must do the same.
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex } from "@noble/hashes/utils";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import { dropHeld, heldNotes, noteAnswered, noteSending, setFold } from "./signed-log";
import { wireOf } from "./signed-reader";
import {
    DAY_MS,
    KEPT_BYTES,
    LINE_BYTES,
    MOST_ACTIONS,
    ROW_BYTES,
    SMALL_ARGUMENT,
    type SignedKeep,
    type SignedRow,
    type SignedStore,
    TAB_QUOTA,
    defaultKeep,
    foldNoted,
    idbSigned,
    keptHere,
    keptSaid,
    memorySigned,
    merged,
    prunedOf,
    rowOf,
    tellLevel,
    weightOf,
} from "./signed-rows";
import { HOST_SIGNED_ACCOUNTS, HOST_SIGNED_DB, HOST_SIGNED_LARGE, HOST_SIGNED_LINES, HOST_SIGNED_READERS, HOST_SIGNED_STORE, HOST_SIGNED_STORES, HOST_SIGNED_VERSION } from "./storage-keys";
import { packSignedTransaction, packTransaction } from "./transaction";

const CHAIN = "c0ffee";
const NONE: SignedKeep = { keepDays: 0, quota: 0 };
const EMPTY = { bytes: 0, rowBytes: 0, whole: 0, pruned: 0, remembered: 0, lines: 0, oldest: 0 };

const filled = (n: number, from = 0) => Uint8Array.from({ length: n }, (_, i) => (i + from) & 0xff);
/** A signed transaction of `sender` with one action on `tokens` for each of `data`. */
const signed = (data: Uint8Array[], sender = "alice") => {
    const actions = data.map((d, i) => ({ sender, service: "tokens", method: i === 0 ? "transfer" : "credit", data: d }));
    const tx = packTransaction(actions, { expiration: 1_800_000_000n, refBlockSuffix: 0xdeadbeef, flags: 0, refBlockIndex: 7 }, []);
    return { tx, bytes: packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]) };
};
const note = (size: number, at: number, person = "alice") => ({ v: 1 as const, at, to: "", size, path: "plugin" as const, person });
const name = (at: number) => `aa${String(at).padStart(8, "0")}`;
/** A small whole row sent at `at`: one argument of `n` bytes, different for each time. */
const small = (at: number, n = 40, person = "alice") => {
    const { bytes } = signed([filled(n, at)], person);
    return rowOf(name(at), note(bytes.length, at, person), bytes);
};
/** A whole row with a large part: a small argument and one of `n` bytes above the small bound. */
const large = (at: number, n = 100 * 1024) => {
    const { bytes } = signed([filled(40, at), filled(n, at + 1)]);
    return rowOf(name(at), note(bytes.length, at), bytes);
};
const names = (rows: SignedRow[]) => rows.map((row) => row.at);
const holds = (rows: SignedRow[]) => rows.map((row) => `${row.at} ${wireOf(row, "list").holds}`);

const stores: [string, () => { store: SignedStore; fake?: ReturnType<typeof fakeIndexedDb> }][] = [
    [
        "the browser's database",
        () => {
            const fake = fakeIndexedDb();
            return { store: idbSigned(fake.idb, () => undefined), fake };
        },
    ],
    ["the store in memory", () => ({ store: memorySigned() })],
];

beforeAll(() => void vi.stubGlobal("IDBKeyRange", fakeKeyRange));
afterAll(() => void vi.unstubAllGlobals());
afterEach(() => {
    for (const [held] of heldNotes()) dropHeld(held);
});

describe("what a row is counted as", () => {
    it("what it keeps of the transaction and a fixed figure for the rest: the bytes of a whole row; of a pruned form its small arguments and 32 for each hash; of a row that names its actions only the fixed figure", () => {
        const whole = small(10);
        expect(weightOf(whole)).toBe(whole.bytes!.length + ROW_BYTES);
        const { bytes } = signed([filled(40, 1), filled(KEPT_BYTES, 2)]);
        const pruned = rowOf("n", note(bytes.length, 20), bytes);
        expect(pruned.pruned).toBe(true);
        expect(weightOf(pruned)).toBe(40 + 32 + ROW_BYTES);
        expect(weightOf(rowOf("n", note(9000, 30), undefined))).toBe(ROW_BYTES);
        expect([ROW_BYTES, LINE_BYTES]).toEqual([256, 24]);
    });
    it("the pruned form of a whole row is what a transaction too large to keep is given: its small arguments, of a large one the size and the SHA-256; one that is not whole is itself", () => {
        const row = large(10, SMALL_ARGUMENT + 1);
        const less = prunedOf(row);
        expect(less.bytes).toBeUndefined();
        expect(less).toMatchObject({ pruned: true, id: row.id, size: row.size, at: 10, name: row.name });
        expect(less.actions).toEqual([
            { sender: "alice", service: "tokens", method: "transfer", size: 40, data: filled(40, 10) },
            { sender: "alice", service: "tokens", method: "credit", size: SMALL_ARGUMENT + 1, hash: sha256(filled(SMALL_ARGUMENT + 1, 11)) },
        ]);
        expect(prunedOf(less)).toBe(less);
        // (Bytes that are no transaction: their size and why stay, and the row does not say it holds a pruned form.)
        const junk = rowOf("n", note(5, 30), Uint8Array.of(1, 2, 3, 4, 5));
        expect(prunedOf(junk)).toEqual({ ...junk, bytes: undefined });
        expect("bytes" in prunedOf(junk) || "pruned" in prunedOf(junk)).toBe(false);
    });
});

describe("a writing never keeps less than what is there", () => {
    const { bytes } = signed([filled(40, 1), filled(KEPT_BYTES, 2)]);
    // (The same note folded twice, by foldings that disagree on whether everything is kept.)
    const whole = rowOf("aa000010", note(bytes.length, 10), bytes, true);
    const pruned = rowOf("aa000010", note(bytes.length, 10), bytes, false);
    const unread = rowOf("aa000010", note(bytes.length, 10), undefined);
    it("whole, then pruned: it stays whole; pruned, then whole: it is whole; and neither is lost to a writing that holds nothing", () => {
        expect(pruned.pruned && !pruned.bytes && !!whole.bytes).toBe(true);
        expect(merged(whole, pruned).bytes).toBe(whole.bytes);
        expect(merged(whole, pruned).pruned).toBeUndefined();
        expect(merged(pruned, whole).bytes).toBe(whole.bytes);
        expect(merged(pruned, unread)).toMatchObject({ pruned: true, id: pruned.id });
        expect(merged(unread, pruned)).toMatchObject({ pruned: true, id: pruned.id });
        // (The answer of the later writing is taken all the same.)
        expect(merged(whole, { ...pruned, answer: { at: 12, status: 200 } })).toMatchObject({ answer: { status: 200 } });
        expect(merged(whole, { ...pruned, answer: { at: 12, status: 200 } }).bytes).toBe(whole.bytes);
        // (Of two writings that hold as much, the later is the one kept, as it was before there were depths.)
        const later = { ...whole };
        expect(merged(whole, later)).toBe(later);
        expect(merged(pruned, { ...pruned, words: "later" }).words).toBe("later");
        // (Bytes that are no transaction, kept, are not lost to a later writing without them: neither has an id.)
        const junk = rowOf("aa000020", note(3, 20), Uint8Array.of(1, 2, 3));
        expect(merged(junk, rowOf("aa000020", note(3, 20), undefined)).bytes).toEqual(Uint8Array.of(1, 2, 3));
    });
    for (const [where, make] of stores)
        it(`${where}: the row that is kept, and the count, follow`, async () => {
            const { store } = make();
            await store.put(CHAIN, whole);
            await store.put(CHAIN, pruned);
            expect(holds(await store.list(CHAIN, "alice"))).toEqual(["10 whole"]);
            expect(await store.space(CHAIN, "alice")).toMatchObject({ whole: 1, pruned: 0, bytes: weightOf(whole) + LINE_BYTES });
            const other = make().store;
            await other.put(CHAIN, pruned);
            expect(await other.space(CHAIN, "alice")).toMatchObject({ whole: 0, pruned: 1, bytes: weightOf(pruned) + LINE_BYTES });
            await other.put(CHAIN, whole);
            expect(holds(await other.list(CHAIN, "alice"))).toEqual(["10 whole"]);
            expect(await other.space(CHAIN, "alice")).toMatchObject({ whole: 1, pruned: 0, bytes: weightOf(whole) + LINE_BYTES });
        });
});

for (const [where, make] of stores)
    describe(`the count of what an account's records use, in ${where}`, () => {
        it("is kept as rows are written: how many whole, how many less than whole, the bytes of each and of its remembered line, the oldest; a row written again is counted once", async () => {
            const { store } = make();
            expect(await store.space(CHAIN, "alice")).toEqual(EMPTY);
            const [a, b] = [small(30), large(20)];
            const { bytes } = signed([filled(40, 1), filled(KEPT_BYTES, 2)]);
            const c = rowOf(name(40), note(bytes.length, 40), bytes);
            // (A row whose bytes were not kept: it has no id, and so no remembered line.)
            const d = rowOf(name(50), note(700, 50), undefined);
            for (const row of [a, b, c, d]) await store.put(CHAIN, row);
            // (The rows' bytes are counted apart from the lines': the quota bounds the rows'.)
            const rows = weightOf(a) + weightOf(b) + weightOf(c) + weightOf(d);
            const counted = { bytes: rows + 3 * LINE_BYTES, rowBytes: rows, whole: 2, pruned: 2, remembered: 0, lines: 3, oldest: 20 };
            expect(await store.space(CHAIN, "alice")).toEqual(counted);
            // The answer comes and the row is written again: nothing more is counted.
            await store.put(CHAIN, { ...a, answer: { at: 31, status: 200, level: "block", outcome: "ok" } });
            await store.put(CHAIN, rowOf(a.name, { ...note(a.size, 30), answer: { at: 32, status: 200 } }, undefined));
            expect(await store.space(CHAIN, "alice")).toEqual(counted);
            // The page that still holds the bytes folds `d` again: it is whole now, counted as whole, and has its line.
            const again = signed([filled(600, 9)]);
            const whole = rowOf(d.name, note(again.bytes.length, 50), again.bytes);
            await store.put(CHAIN, whole);
            const now = rows - weightOf(d) + weightOf(whole);
            expect(await store.space(CHAIN, "alice")).toEqual({ bytes: now + 4 * LINE_BYTES, rowBytes: now, whole: 3, pruned: 1, remembered: 0, lines: 4, oldest: 20 });
        });
        it("is the account's own, on this network", async () => {
            const { store } = make();
            await store.put(CHAIN, small(10));
            await store.put(CHAIN, small(20, 40, "bob"));
            await store.put("beef", small(30));
            expect(await store.space(CHAIN, "alice")).toMatchObject({ whole: 1, oldest: 10 });
            expect(await store.space(CHAIN, "bob")).toMatchObject({ whole: 1, oldest: 20 });
            expect(await store.space("beef", "alice")).toMatchObject({ whole: 1, oldest: 30 });
            expect(await store.space(CHAIN, "carol")).toMatchObject({ whole: 0, bytes: 0, oldest: 0 });
            // (What the settings remove is that account's too.)
            await store.settle(CHAIN, "alice", { keepDays: 1, quota: 0 }, 50 + 2 * DAY_MS);
            expect([names(await store.list(CHAIN, "alice")), names(await store.list(CHAIN, "bob")), names(await store.list("beef", "alice"))]).toEqual([[], [20], [30]]);
        });
        it("the person's settings are kept beside it, for the account; none until they set them; setting them removes nothing and counts nothing", async () => {
            const { store } = make();
            await store.put(CHAIN, small(10));
            const before = await store.space(CHAIN, "alice");
            expect("keep" in before).toBe(false);
            await store.setKeep(CHAIN, "alice", { keepDays: 30, quota: 64 * 1024 * 1024 });
            expect(await store.space(CHAIN, "alice")).toEqual({ ...before, keep: { keepDays: 30, quota: 64 * 1024 * 1024 } });
            expect("keep" in (await store.space(CHAIN, "bob"))).toBe(false);
            await store.setKeep(CHAIN, "alice", NONE);
            expect((await store.space(CHAIN, "alice")).keep).toEqual(NONE);
            // (A row written after keeps them.)
            await store.put(CHAIN, small(20));
            expect(await store.space(CHAIN, "alice")).toMatchObject({ whole: 2, keep: NONE });
            // (Set before anything was sent.)
            await store.setKeep(CHAIN, "carol", { keepDays: 90, quota: 0 });
            expect(await store.space(CHAIN, "carol")).toEqual({ ...EMPTY, keep: { keepDays: 90, quota: 0 } });
        });
    });

for (const [where, make] of stores)
    describe(`what the settings remove, in ${where}`, () => {
        const NOW = 100 * DAY_MS;
        const days = (n: number) => NOW - n * DAY_MS;

        it("no limit of either removes nothing", async () => {
            const { store } = make();
            for (const row of [small(days(400)), large(days(300))]) await store.put(CHAIN, row);
            expect(await store.settle(CHAIN, "alice", NONE, NOW)).toEqual({ toPruned: 0, toRemembered: 0, bytes: 0 });
            expect(names(await store.list(CHAIN, "alice"))).toEqual([days(300), days(400)]);
        });
        it("THE AGE: a row sent more than that many days ago becomes its remembered line, to the millisecond; what is remembered is counted, and the rest is as it was", async () => {
            const { store } = make();
            const rows = [small(days(30) - 1), large(days(31)), small(days(30)), small(days(1))];
            for (const row of rows) await store.put(CHAIN, row);
            const before = await store.space(CHAIN, "alice");
            const removed = await store.settle(CHAIN, "alice", { keepDays: 30, quota: 0 }, NOW);
            expect(removed).toEqual({ toPruned: 0, toRemembered: 2, bytes: weightOf(rows[0]) + weightOf(rows[1]) });
            expect(holds(await store.list(CHAIN, "alice"))).toEqual([`${days(1)} whole`, `${days(30)} whole`]);
            // (No line goes: the three transactions of the four rows stay counted, 24 bytes each.)
            expect(before.lines).toBe(3);
            expect(await store.space(CHAIN, "alice")).toEqual({ bytes: before.bytes - removed.bytes, rowBytes: before.rowBytes - removed.bytes, whole: 2, pruned: 0, remembered: 2, lines: 3, oldest: days(30) });
            // Again at the same moment: nothing more.
            expect(await store.settle(CHAIN, "alice", { keepDays: 30, quota: 0 }, NOW)).toEqual({ toPruned: 0, toRemembered: 0, bytes: 0 });
        });
        it("THE QUOTA, FIRST: the oldest whole rows that have a large part keep their pruned form, as few as bring the count under; no row goes, and a newer large one is not touched before an older one", async () => {
            const { store } = make();
            const rows = [small(10), large(20), small(30), large(40), large(50), small(60)];
            for (const row of rows) await store.put(CHAIN, row);
            const all = (await store.space(CHAIN, "alice")).rowBytes;
            const saves = (row: SignedRow) => weightOf(row) - weightOf(prunedOf(row));
            // One byte under what is there: the oldest large row is pruned, and that is enough.
            expect(await store.settle(CHAIN, "alice", { keepDays: 0, quota: all - 1 }, NOW)).toEqual({ toPruned: 1, toRemembered: 0, bytes: saves(rows[1]) });
            expect(holds(await store.list(CHAIN, "alice"))).toEqual(["60 whole", "50 whole", "40 whole", "30 whole", "20 pruned", "10 whole"]);
            expect(await store.get(CHAIN, "alice", 20, name(20))).toEqual(prunedOf(rows[1]));
            expect(await store.space(CHAIN, "alice")).toMatchObject({ rowBytes: all - saves(rows[1]), bytes: all - saves(rows[1]) + 6 * LINE_BYTES, whole: 5, pruned: 1, remembered: 0, oldest: 10 });
            // Exactly what is there now: nothing is over, nothing is removed.
            expect(await store.settle(CHAIN, "alice", { keepDays: 0, quota: all - saves(rows[1]) }, NOW)).toEqual({ toPruned: 0, toRemembered: 0, bytes: 0 });
            // Under by more than the next large row frees: the two that are left are pruned, oldest first; still no row goes.
            const quota = all - saves(rows[1]) - saves(rows[3]) - 1;
            expect(await store.settle(CHAIN, "alice", { keepDays: 0, quota }, NOW)).toEqual({ toPruned: 2, toRemembered: 0, bytes: saves(rows[3]) + saves(rows[4]) });
            expect(holds(await store.list(CHAIN, "alice"))).toEqual(["60 whole", "50 pruned", "40 pruned", "30 whole", "20 pruned", "10 whole"]);
        });
        it("THE QUOTA, THEN: with no large part left to prune, the oldest rows become their remembered lines, as few as bring the count under; never a newer row before an older one", async () => {
            const { store } = make();
            const rows = [small(10), large(20), small(30), small(40)];
            for (const row of rows) await store.put(CHAIN, row);
            const all = (await store.space(CHAIN, "alice")).rowBytes;
            const less = prunedOf(rows[1]);
            // Under what pruning alone can reach by one byte: the large one is pruned, then the oldest row goes.
            const quota = all - (weightOf(rows[1]) - weightOf(less)) - 1;
            expect(await store.settle(CHAIN, "alice", { keepDays: 0, quota }, NOW)).toEqual({ toPruned: 1, toRemembered: 1, bytes: weightOf(rows[1]) - weightOf(less) + weightOf(rows[0]) });
            expect(holds(await store.list(CHAIN, "alice"))).toEqual(["40 whole", "30 whole", "20 pruned"]);
            expect(await store.space(CHAIN, "alice")).toMatchObject({ whole: 2, pruned: 1, remembered: 1, oldest: 20 });
            // A quota no row fits in: every row goes, oldest first, and the lines are still there and counted.
            expect(await store.settle(CHAIN, "alice", { keepDays: 0, quota: 1 }, NOW)).toMatchObject({ toPruned: 0, toRemembered: 3 });
            expect(await store.list(CHAIN, "alice")).toEqual([]);
            expect(await store.space(CHAIN, "alice")).toEqual({ bytes: 4 * LINE_BYTES, rowBytes: 0, whole: 0, pruned: 0, remembered: 4, lines: 4, oldest: 0 });
            // (What is remembered is never removed, and with every row gone the count is under: nothing more, and it ends.)
            expect(await store.settle(CHAIN, "alice", { keepDays: 0, quota: 1 }, NOW)).toEqual({ toPruned: 0, toRemembered: 0, bytes: 0 });
            expect((await store.space(CHAIN, "alice")).remembered).toBe(4);
        });
        it("THE QUOTA BOUNDS THE ROWS, NOT WHAT IS REMEMBERED: where the lines alone are more than the quota, a new row is still kept", async () => {
            const { store } = make();
            // Thirty transactions sent and gone: thirty lines, which nothing removes.
            for (let at = 1; at <= 30; ++at) await store.put(CHAIN, small(at));
            await store.settle(CHAIN, "alice", { keepDays: 0, quota: 1 }, NOW);
            const next = small(100);
            const quota = weightOf(next);
            expect(await store.space(CHAIN, "alice")).toMatchObject({ rowBytes: 0, lines: 30, bytes: 30 * LINE_BYTES });
            expect(30 * LINE_BYTES).toBeGreaterThan(quota);
            await store.put(CHAIN, next);
            expect(await store.settle(CHAIN, "alice", { keepDays: 0, quota }, NOW)).toEqual({ toPruned: 0, toRemembered: 0, bytes: 0 });
            expect(names(await store.list(CHAIN, "alice"))).toEqual([100]);
            // (One byte less than the row: it goes. The quota is held against the rows' bytes, to the byte.)
            expect(await store.settle(CHAIN, "alice", { keepDays: 0, quota: quota - 1 }, NOW)).toEqual({ toPruned: 0, toRemembered: 1, bytes: quota });
        });
        it("THE STORE TAKES ONLY WHOLE NUMBERS, 0 OR MORE, for the two settings and for the time they are applied at: anything else is refused and changes nothing", async () => {
            const { store } = make();
            await store.put(CHAIN, small(10));
            await store.setKeep(CHAIN, "alice", { keepDays: 7, quota: 4096 });
            const before = await store.space(CHAIN, "alice");
            for (const bad of [NaN, -1, 1.5, Infinity, "5", undefined, null]) {
                for (const keep of [{ keepDays: bad, quota: 0 }, { keepDays: 0, quota: bad }]) {
                    await expect(store.setKeep(CHAIN, "alice", keep as SignedKeep), JSON.stringify(keep)).rejects.toThrow(/whole number/);
                    await expect(store.settle(CHAIN, "alice", keep as SignedKeep, NOW), JSON.stringify(keep)).rejects.toThrow(/whole number/);
                    await expect(store.settle(CHAIN, "alice", keep as SignedKeep, NOW, true), JSON.stringify(keep)).rejects.toThrow(/whole number/);
                }
                if (bad !== undefined) await expect(store.settle(CHAIN, "alice", { keepDays: 1, quota: 1 }, bad as number), String(bad)).rejects.toThrow(/whole number/);
            }
            await expect(store.setKeep(CHAIN, "alice", undefined as unknown as SignedKeep)).rejects.toThrow(/whole number/);
            expect(await store.space(CHAIN, "alice")).toEqual(before);
            expect(names(await store.list(CHAIN, "alice"))).toEqual([10]);
        });
        it("a whole row with no large part is not pruned for the quota: its pruned form would save a signature and lose the bytes; one that names fewer actions than it has, or is no transaction, has a large part", async () => {
            const { store } = make();
            const many = (() => {
                const { bytes } = signed(Array.from({ length: MOST_ACTIONS + 1 }, (_, i) => filled(2, i)));
                return rowOf(name(20), note(bytes.length, 20), bytes);
            })();
            const junk = rowOf(name(30), note(500, 30), filled(500));
            // (An argument of exactly the small bound is not a large part: the pruned form keeps it.)
            for (const row of [small(10, SMALL_ARGUMENT), many, junk, small(40)]) await store.put(CHAIN, row);
            const all = (await store.space(CHAIN, "alice")).rowBytes;
            expect(await store.settle(CHAIN, "alice", { keepDays: 0, quota: all - 1 }, NOW)).toMatchObject({ toPruned: 1, toRemembered: 0 });
            expect(holds(await store.list(CHAIN, "alice"))).toEqual(["40 whole", "30 whole", "20 pruned", "10 whole"]);
            expect(await store.settle(CHAIN, "alice", { keepDays: 0, quota: (await store.space(CHAIN, "alice")).rowBytes - 1 }, NOW)).toMatchObject({ toPruned: 1, toRemembered: 0 });
            expect(holds(await store.list(CHAIN, "alice"))).toEqual(["40 whole", "30 names", "20 pruned", "10 whole"]);
            // Nothing large is left: now the oldest row goes, and the small whole rows were never pruned.
            expect(await store.settle(CHAIN, "alice", { keepDays: 0, quota: (await store.space(CHAIN, "alice")).rowBytes - 1 }, NOW)).toMatchObject({ toPruned: 0, toRemembered: 1 });
            expect(holds(await store.list(CHAIN, "alice"))).toEqual(["40 whole", "30 names", "20 pruned"]);
        });
        it("THE AGE AND THE QUOTA TOGETHER: the age first; a row that went for its age is not pruned too, and what it freed counts toward the quota", async () => {
            const { store } = make();
            const rows = [large(days(40)), small(days(35)), large(days(20)), small(days(10)), large(days(5))];
            for (const row of rows) await store.put(CHAIN, row);
            const all = (await store.space(CHAIN, "alice")).rowBytes;
            const aged = weightOf(rows[0]) + weightOf(rows[1]);
            // The age alone frees enough for this quota: nothing is pruned.
            expect(await store.settle(CHAIN, "alice", { keepDays: 30, quota: all - aged }, NOW, true)).toEqual({ toPruned: 0, toRemembered: 2, bytes: aged });
            // One byte less: the oldest large row that is left is pruned, not the one that went.
            const saved = weightOf(rows[2]) - weightOf(prunedOf(rows[2]));
            expect(await store.settle(CHAIN, "alice", { keepDays: 30, quota: all - aged - 1 }, NOW)).toEqual({ toPruned: 1, toRemembered: 2, bytes: aged + saved });
            expect(holds(await store.list(CHAIN, "alice"))).toEqual([`${days(5)} whole`, `${days(10)} whole`, `${days(20)} pruned`]);
        });
        it("A DRY RUN says what would be removed and writes nothing: the same figures as the run that follows, whatever is removed and why", async () => {
            for (const keep of [
                { keepDays: 30, quota: 0 },
                { keepDays: 0, quota: 90_000 },
                { keepDays: 0, quota: 1500 },
                { keepDays: 30, quota: 1500 },
                // (Two go for their age, the large ones left are pruned, and still rows must go: none of them a second time.)
                { keepDays: 30, quota: 500 },
                { keepDays: 3, quota: 300 },
                NONE,
            ]) {
                const { store } = make();
                const rows = [large(days(40)), small(days(35)), large(days(20)), small(days(10)), large(days(5), 30_000), small(days(4))];
                for (const row of rows) await store.put(CHAIN, row);
                const [listed, counted] = [await store.list(CHAIN, "alice"), await store.space(CHAIN, "alice")];
                const said = await store.settle(CHAIN, "alice", keep, NOW, true);
                expect(await store.list(CHAIN, "alice"), JSON.stringify(keep)).toEqual(listed);
                expect(await store.space(CHAIN, "alice"), JSON.stringify(keep)).toEqual(counted);
                expect(await store.settle(CHAIN, "alice", keep, NOW), JSON.stringify(keep)).toEqual(said);
                expect((await store.space(CHAIN, "alice")).bytes, JSON.stringify(keep)).toBe(counted.bytes - said.bytes);
                // And the count is what counting again gives: each row that is left as it is now, and a line for each
                // transaction (the six rows are three), remembered only when no row of it is left.
                const left = await store.list(CHAIN, "alice");
                const [sent, held] = [new Set(rows.map((row) => row.id)), new Set(left.map((row) => row.id))];
                expect(await store.space(CHAIN, "alice"), JSON.stringify(keep)).toMatchObject({
                    bytes: left.reduce((sum, row) => sum + weightOf(row), 0) + sent.size * LINE_BYTES,
                    rowBytes: left.reduce((sum, row) => sum + weightOf(row), 0),
                    lines: sent.size,
                    whole: left.filter((row) => row.bytes).length,
                    pruned: left.filter((row) => !row.bytes).length,
                    remembered: [...sent].filter((id) => !held.has(id)).length,
                });
            }
        });
        it("WHAT IS REMEMBERED: of every transaction that had an id, whatever was removed; one sent again is no longer remembered only; two rows of one transaction are remembered once, when both are gone", async () => {
            const { store } = make();
            const once = small(10);
            const { bytes } = signed([filled(40, 77)]);
            const [first, second] = [rowOf(name(20), note(bytes.length, 20), bytes), rowOf(name(30), note(bytes.length, 30), bytes)];
            const unread = rowOf(name(5), note(700, 5), undefined);
            for (const row of [once, first, second, unread]) await store.put(CHAIN, row);
            // (Its answer comes, and the row is written again: its line still says one row holds it.)
            await store.put(CHAIN, { ...once, answer: { at: 11, status: 200 } });
            // (Three rows have an id, of two transactions: two lines. The row without one has none.)
            expect(await store.space(CHAIN, "alice")).toMatchObject({ remembered: 0, bytes: weightOf(once) + 2 * weightOf(first) + weightOf(unread) + 2 * LINE_BYTES });
            await store.settle(CHAIN, "alice", { keepDays: 1, quota: 0 }, 25 + DAY_MS);
            // The row with no id is gone with nothing remembered; `once` is remembered only; the other transaction still has a row.
            expect(names(await store.list(CHAIN, "alice"))).toEqual([30]);
            expect(await store.space(CHAIN, "alice")).toMatchObject({ remembered: 1, bytes: weightOf(second) + 2 * LINE_BYTES });
            await store.settle(CHAIN, "alice", { keepDays: 1, quota: 0 }, 35 + DAY_MS);
            expect(await store.space(CHAIN, "alice")).toEqual({ bytes: 2 * LINE_BYTES, rowBytes: 0, whole: 0, pruned: 0, remembered: 2, lines: 2, oldest: 0 });
            // The same transaction is sent again, long after: it has a row again, and its line is the one it had.
            await store.put(CHAIN, rowOf(name(900), note(bytes.length, 900), bytes));
            expect(await store.space(CHAIN, "alice")).toEqual({ bytes: weightOf(first) + 2 * LINE_BYTES, rowBytes: weightOf(first), whole: 1, pruned: 0, remembered: 1, lines: 2, oldest: 900 });
        });
    });

describe("in the browser's database", () => {
    const raw = (fake: ReturnType<typeof fakeIndexedDb>, store: string, key: unknown[]) =>
        new Promise<unknown>((resolve, reject) => {
            const open = fake.idb.open(HOST_SIGNED_DB);
            open.onerror = () => reject(open.error);
            open.onsuccess = () => {
                const got = open.result.transaction(store, "readonly").objectStore(store).get(key as IDBValidKey);
                got.onsuccess = () => resolve(got.result);
            };
        });

    it("WHAT IS REMEMBERED is at [chain, account, the first 16 bytes of the id]: the date the transaction was first sent and how many rows hold it; bytes, not text", async () => {
        const fake = fakeIndexedDb();
        const store = idbSigned(fake.idb, () => undefined);
        const { bytes, tx } = signed([filled(40, 77)]);
        await store.put(CHAIN, rowOf(name(30), note(bytes.length, 30), bytes));
        await store.put(CHAIN, rowOf(name(20), note(bytes.length, 20), bytes));
        const half = sha256(tx).subarray(0, 16);
        expect(fake.keys(HOST_SIGNED_DB, HOST_SIGNED_LINES)).toEqual([[CHAIN, "alice", half]]);
        expect(await raw(fake, HOST_SIGNED_LINES, [CHAIN, "alice", half])).toEqual({ at: 20, rows: 2 });
        await store.settle(CHAIN, "alice", { keepDays: 1, quota: 0 }, 25 + DAY_MS);
        expect(await raw(fake, HOST_SIGNED_LINES, [CHAIN, "alice", half])).toEqual({ at: 20, rows: 1 });
        await store.settle(CHAIN, "alice", { keepDays: 1, quota: 0 }, 35 + DAY_MS);
        expect(await raw(fake, HOST_SIGNED_LINES, [CHAIN, "alice", half])).toEqual({ at: 20, rows: 0 });
        expect(fake.keys(HOST_SIGNED_DB, HOST_SIGNED_STORE)).toEqual([]);
        expect(bytesToHex(half)).toHaveLength(32);
    });
    it("THE WHOLE ROWS THAT HAVE A LARGE PART are listed apart, so that the oldest is found without reading every row: listed when written, not when pruned or gone", async () => {
        const fake = fakeIndexedDb();
        const store = idbSigned(fake.idb, () => undefined);
        const listed = () => fake.keys(HOST_SIGNED_DB, HOST_SIGNED_LARGE)!.map((key) => (key as unknown[])[2]);
        for (const row of [small(10), large(20), large(30), small(40)]) await store.put(CHAIN, row);
        expect(listed()).toEqual([20, 30]);
        // (Written again with its answer: listed once.)
        await store.put(CHAIN, { ...large(20), answer: { at: 21, status: 200 } });
        expect(listed()).toEqual([20, 30]);
        await store.settle(CHAIN, "alice", { keepDays: 0, quota: (await store.space(CHAIN, "alice")).rowBytes - 1 }, 50);
        expect(listed()).toEqual([30]);
        await store.settle(CHAIN, "alice", { keepDays: 1, quota: 0 }, 35 + DAY_MS);
        expect(listed()).toEqual([]);
        expect(names(await store.list(CHAIN, "alice"))).toEqual([40]);
        // (A dry run leaves the list as it is.)
        await store.put(CHAIN, large(50));
        await store.settle(CHAIN, "alice", { keepDays: 0, quota: 1 }, 60, true);
        expect(listed()).toEqual([50]);
    });
    it("A KEY IN THAT LIST WITH NO ROW UNDER IT does not end the run, or every run after it: it goes, and the next large row is pruned", async () => {
        const fake = fakeIndexedDb();
        const store = idbSigned(fake.idb, () => undefined);
        for (const row of [small(10), large(20)]) await store.put(CHAIN, row);
        // (It should not be there. Put there by hand, before the row that is.)
        const stale = [CHAIN, "alice", 5, name(5)];
        await new Promise<void>((resolve, reject) => {
            const open = fake.idb.open(HOST_SIGNED_DB);
            open.onerror = () => reject(open.error);
            open.onsuccess = () => {
                const tx = open.result.transaction(HOST_SIGNED_LARGE, "readwrite");
                tx.objectStore(HOST_SIGNED_LARGE).put(1, stale as IDBValidKey);
                tx.oncomplete = () => resolve();
            };
        });
        const listed = () => fake.keys(HOST_SIGNED_DB, HOST_SIGNED_LARGE)!.map((key) => (key as unknown[])[2]);
        expect(listed()).toEqual([5, 20]);
        const quota = (await store.space(CHAIN, "alice")).rowBytes - 1;
        // A dry run passes it by and writes nothing: the key is still there.
        const said = await store.settle(CHAIN, "alice", { keepDays: 0, quota }, 50, true);
        expect(said).toMatchObject({ toPruned: 1, toRemembered: 0 });
        expect(listed()).toEqual([5, 20]);
        expect(await store.settle(CHAIN, "alice", { keepDays: 0, quota }, 50)).toEqual(said);
        expect(listed()).toEqual([]);
        expect(holds(await store.list(CHAIN, "alice"))).toEqual(["20 pruned", "10 whole"]);
    });
    it("A DRY RUN opens the database for reading only: it cannot write, whatever it works out", async () => {
        const fake = fakeIndexedDb();
        const modes: string[] = [];
        const watched = {
            ...fake.idb,
            open: (...asked: Parameters<IDBFactory["open"]>) => {
                const request = fake.idb.open(...asked);
                // (When the database is handed over, its `transaction` is watched: the mode each one is opened in.)
                let then: (() => void) | null = null;
                Object.defineProperty(request, "onsuccess", {
                    set: (run: () => void) => {
                        then = () => {
                            const db = request.result as unknown as { transaction(on: unknown, mode?: string): unknown };
                            const real = db.transaction.bind(db);
                            db.transaction = (on, mode) => (modes.push(mode ?? "readonly"), real(on, mode));
                            run();
                        };
                    },
                    get: () => then,
                });
                return request;
            },
        } as IDBFactory;
        const store = idbSigned(watched, () => undefined);
        for (const row of [large(10), small(20)]) await store.put(CHAIN, row);
        modes.length = 0;
        await store.settle(CHAIN, "alice", { keepDays: 0, quota: 1 }, 50, true);
        expect(modes).toEqual(["readonly"]);
        await store.settle(CHAIN, "alice", { keepDays: 0, quota: 1 }, 50);
        expect(modes).toEqual(["readonly", "readwrite"]);
    });
    it("A DATABASE OF AN EARLIER FORM IS MADE ANEW, not read: its rows and its leave are gone, and the stores of this form are there", async () => {
        const fake = fakeIndexedDb();
        await new Promise<void>((resolve) => {
            const open = fake.idb.open(HOST_SIGNED_DB, 1);
            open.onupgradeneeded = () => {
                open.result.createObjectStore(HOST_SIGNED_STORE);
                open.result.createObjectStore(HOST_SIGNED_READERS);
                open.result.createObjectStore("of-no-form-at-all");
            };
            open.onsuccess = () => {
                const tx = open.result.transaction([HOST_SIGNED_STORE, HOST_SIGNED_READERS], "readwrite");
                tx.objectStore(HOST_SIGNED_STORE).put({ v: 1, name: "aa000001", at: 10, id: "ab".repeat(32), account: "alice", actions: [] }, [CHAIN, "alice", 10, "aa000001"]);
                tx.objectStore(HOST_SIGNED_READERS).put({ allowed: true, at: 1 }, [CHAIN, "alice", "activity"]);
                tx.oncomplete = () => resolve();
            };
        });
        expect(HOST_SIGNED_VERSION).toBe(2);
        const store = idbSigned(fake.idb, () => undefined);
        expect(await store.list(CHAIN, "alice")).toEqual([]);
        expect(await store.mayRead(CHAIN, "alice", "activity")).toBe(false);
        expect(await store.space(CHAIN, "alice")).toEqual(EMPTY);
        for (const made of HOST_SIGNED_STORES) expect(fake.keys(HOST_SIGNED_DB, made), made).toEqual([]);
        expect(fake.keys(HOST_SIGNED_DB, "of-no-form-at-all")).toBeUndefined();
        expect([...HOST_SIGNED_STORES]).toEqual([HOST_SIGNED_STORE, HOST_SIGNED_READERS, HOST_SIGNED_LINES, HOST_SIGNED_ACCOUNTS, HOST_SIGNED_LARGE]);
        // (Opened again at this form: nothing is made anew a second time.)
        await store.put(CHAIN, small(10));
        expect(names(await idbSigned(fake.idb, () => undefined).list(CHAIN, "alice"))).toEqual([10]);
    });
});

describe("the fold applies the person's settings to each account it wrote to", () => {
    afterEach(() => tellLevel(undefined));
    /** `persisted`: what the browser answers when asked whether it keeps this storage (absent: it has no such call); `level`: what Home told this window. */
    const folded = async (deps: { everything?: () => Promise<boolean>; keep?: SignedKeep; now?: number; persisted?: boolean; level?: unknown }) => {
        setFold(undefined);
        vi.stubGlobal("navigator", deps.persisted === undefined ? {} : { storage: { persisted: async () => deps.persisted } });
        if ("level" in deps) tellLevel(deps.level);
        const store = memorySigned();
        if (deps.keep) await store.setKeep(CHAIN, "alice", deps.keep);
        const seen: { account: string; keep: SignedKeep; now: number; dry: boolean | undefined }[] = [];
        const watched: SignedStore = { ...store, settle: (chain, account, keep, now, dry) => (seen.push({ account, keep, now, dry }), store.settle(chain, account, keep, now, dry)) };
        for (const at of [1000, 2000, 3000]) noteAnswered(noteSending(signed([filled(40, at)]).bytes, { path: "plugin", person: "alice" }, undefined, at), 200, "{}", at + 1);
        noteAnswered(noteSending(signed([filled(40, 9)], "bob").bytes, { path: "plugin", person: "bob" }, undefined, 1500), 200, "{}", 1501);
        const real = Date.now();
        await foldNoted({ chain: async () => CHAIN, store: watched, notes: undefined, ...(deps.everything ? { everything: deps.everything } : {}), ...(deps.now === undefined ? {} : { now: () => deps.now! }) });
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        return { store, seen, real };
    };
    it("with none set: no limit of age, and the tab's quota; no limit of space where everything is kept", async () => {
        expect(defaultKeep(false)).toEqual({ keepDays: 0, quota: TAB_QUOTA });
        expect(defaultKeep(true)).toEqual(NONE);
        expect(TAB_QUOTA).toBe(256 * 1024 * 1024);
        const tab = await folded({});
        expect(tab.seen.map(({ account, keep, dry }) => [account, keep, dry]).sort()).toEqual([
            ["alice", { keepDays: 0, quota: TAB_QUOTA }, undefined],
            ["bob", { keepDays: 0, quota: TAB_QUOTA }, undefined],
        ]);
        // (At the time of the fold.)
        for (const { now } of tab.seen) expect(now - tab.real >= 0 && now - tab.real < 5000).toBe(true);
        const kept = await folded({ everything: async () => true });
        expect(kept.seen.map(({ keep }) => keep)).toEqual([NONE, NONE]);
    });
    it("EVERYTHING IS KEPT where the browser says it keeps this storage, OR Home told this window it is more than a browser tab; \"web\" takes nothing back, and a word that is none of the four is not told", async () => {
        const table: [boolean | undefined, "web" | "installed" | "light" | "full" | undefined, boolean][] = [
            [true, undefined, true],
            [true, "web", true],
            [false, "installed", true],
            [undefined, "light", true],
            [undefined, "full", true],
            [false, "web", false],
            [undefined, "web", false],
            [false, undefined, false],
            [undefined, undefined, false],
        ];
        for (const [persisted, level, kept] of table) expect(keptHere(persisted, level), `${persisted} ${level}`).toBe(kept);
        // What a fold applies where the person set nothing: no limit of space where everything is kept, the tab's quota where it is not.
        const quotas = async (deps: { persisted?: boolean; level?: unknown }) => (await folded(deps)).seen.map(({ keep }) => keep.quota);
        // (A visit in a plain tab, under a browser that keeps the storage: the tab's quota is not put on it.)
        expect(await quotas({ persisted: true, level: "web" })).toEqual([0, 0]);
        expect(await quotas({ persisted: false, level: "installed" })).toEqual([0, 0]);
        expect(await quotas({ persisted: false, level: "web" })).toEqual([TAB_QUOTA, TAB_QUOTA]);
        expect(await quotas({ persisted: false, level: "a word of no level" })).toEqual([TAB_QUOTA, TAB_QUOTA]);
        // WHAT IS SAID OF THE STORAGE to whoever shows it: kept; not kept, where the browser said it may clear it or
        // Home said this window is a browser tab; and nothing where nobody said, which is not "no".
        const said = async (persisted: boolean | undefined, level: unknown) => {
            vi.stubGlobal("navigator", persisted === undefined ? {} : { storage: { persisted: async () => persisted } });
            tellLevel(level);
            return keptSaid();
        };
        expect([await said(true, undefined), await said(true, "web"), await said(false, "installed"), await said(undefined, "full")]).toEqual([true, true, true, true]);
        expect([await said(false, undefined), await said(undefined, "web"), await said(false, "web")]).toEqual([false, false, false]);
        expect(await said(undefined, undefined)).toBeUndefined();
        // (What was told is this window's until it is told again: a fold with nothing said in between follows it; a word that is none of the four takes it back.)
        tellLevel("full");
        expect(await quotas({})).toEqual([0, 0]);
        expect(await quotas({ level: 4 })).toEqual([TAB_QUOTA, TAB_QUOTA]);
    });
    it("with the person's own: theirs, for their account, at the time of the fold; a row too old by them is gone when the fold ends, and remembered", async () => {
        const { store, seen } = await folded({ keep: { keepDays: 1, quota: 0 }, now: 2000 + DAY_MS, everything: async () => true });
        expect(seen.find((s) => s.account === "alice")).toEqual({ account: "alice", keep: { keepDays: 1, quota: 0 }, now: 2000 + DAY_MS, dry: undefined });
        expect(seen.find((s) => s.account === "bob")!.keep).toEqual(NONE);
        expect(names(await store.list(CHAIN, "alice"))).toEqual([3000, 2000]);
        expect(await store.space(CHAIN, "alice")).toMatchObject({ whole: 2, remembered: 1 });
        expect(names(await store.list(CHAIN, "bob"))).toEqual([1500]);
    });
});
