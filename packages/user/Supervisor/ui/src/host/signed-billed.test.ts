// @vitest-environment node
// WHAT A TRANSACTION WAS BILLED, ON ITS ROW (signed-log.ts `heardBilled`, signed-rows.ts `billsFor` and the fold):
// the host's word of an account's bills in a block is held by a page that sent something lately, and tied to a row
// only where one bill and one row of that payer in that block leave no doubt. The tap that hears the bills is
// billed-tap.test.ts; the way they travel from the host to a page is remote-billed.test.ts.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import { BILLED_FOR_MS, type Bill, MOST_BILLED, MOST_BILLS, billedHeld, billedSince, dropHeld, forgetBilled, heardBilled, heldNotes, noteAnswered, noteSending, setFold } from "./signed-log";
import { wireOf } from "./signed-reader";
import { BILLED_ROWS, type SignedRow, type SignedStore, billsFor, foldNoted, idbSigned, memorySigned, merged, rowOf } from "./signed-rows";
import { packSignedTransaction, packTransaction } from "./transaction";

const CHAIN = "c0ffee";
const BLOCK = "cd".repeat(32);
const BILL: Bill = { cpuNs: "1234567", netBytes: "612", diskAdded: "300", diskRemoved: "0", cost: "42" };
const OTHER: Bill = { cpuNs: "9", netBytes: "8", diskAdded: "7", diskRemoved: "6", cost: "-5" };

/** A signed transaction whose first action's sender is `sender`: told apart by `n`. */
const signed = (n = 1, sender = "alice") => {
    const tx = packTransaction([{ sender, service: "tokens", method: "transfer", data: Uint8Array.of(n, 2, 3) }], { expiration: 1_800_000_000n, refBlockSuffix: 0xdeadbeef, flags: 0, refBlockIndex: 7 }, []);
    return packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]);
};
const reply = (block: number, level = "block", outcome = "ok") => JSON.stringify({ level, outcome, id: "ab".repeat(32), block: { number: block, id: BLOCK } });
/** A row of `sender`'s transaction `n`, sent at `at`, that the node says is in `block` (0: not answered). */
const rowIn = (n: number, at: number, block: number, sender = "alice", level = "block", outcome = "ok"): SignedRow => {
    const bytes = signed(n, sender);
    const row = rowOf(`n${n}`, { v: 1, at, to: "", size: bytes.length, path: "plugin" }, bytes);
    return block ? { ...row, answer: { at: at + 1, status: 200, level, outcome, block: { number: block, id: BLOCK } } } : row;
};

/** This origin's localStorage for a test: a map. */
const storage = () => {
    const map = new Map<string, string>();
    return {
        get length() {
            return map.size;
        },
        key: (i: number) => [...map.keys()][i] ?? null,
        getItem: (key: string) => map.get(key) ?? null,
        setItem: (key: string, value: string) => void map.set(key, value),
        removeItem: (key: string) => void map.delete(key),
        clear: () => map.clear(),
    };
};
const before = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
/** The clock the fold is given. */
let clock = 0;
const fold = (store: SignedStore = memorySigned()) => ({ store, run: () => foldNoted({ chain: async () => CHAIN, store, now: () => clock, everything: async () => false }) });
/** A push by this page at `at`, answered at `at + 500` as in `block`. */
const pushed = (n: number, at: number, block: number, sender = "alice") => {
    const sent = noteSending(signed(n, sender), { path: "plugin", app: "wallet" }, undefined, at);
    noteAnswered(sent, 200, reply(block), at + 500);
    return sent!;
};

beforeEach(() => {
    Object.defineProperty(globalThis, "localStorage", { value: storage(), configurable: true, writable: true });
    for (const [name] of heldNotes()) dropHeld(name);
    forgetBilled();
    setFold(undefined);
    clock = 2000;
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    if (before) Object.defineProperty(globalThis, "localStorage", before);
    else delete (globalThis as { localStorage?: unknown }).localStorage;
});

describe("the host's word of a bill, as a page takes it", () => {
    it("ONLY A PAGE THAT SENT SOMETHING LATELY holds it: one that sent nothing holds none, and one that last sent longer ago than the bound holds none", () => {
        heardBilled({ account: "alice", block: 7, count: 1, bill: BILL }, 1200);
        expect(billedHeld(1200)).toEqual([]);
        expect(billedSince()).toBe(false);

        noteSending(signed(), { path: "plugin" }, undefined, 1000);
        heardBilled({ account: "alice", block: 7, count: 1, bill: BILL }, 1000 + BILLED_FOR_MS);
        expect(billedHeld(1000 + BILLED_FOR_MS)).toEqual([{ account: "alice", block: 7, count: 1, bill: BILL }]);
        heardBilled({ account: "alice", block: 8, count: 1, bill: BILL }, 1000 + BILLED_FOR_MS + 1);
        expect(billedHeld(1000 + BILLED_FOR_MS + 1).map((group) => group.block)).toEqual([7]);
    });
    it("it is taken as what it is and nothing else: an account's name, a block's number, how many, and the one bill's five figures as digits", () => {
        noteSending(signed(), { path: "plugin" }, undefined, 1000);
        const good = { account: "alice", block: 7, count: 1, bill: BILL };
        const not: unknown[] = [
            undefined,
            null,
            "alice",
            { ...good, account: 7 },
            { ...good, account: "" },
            { ...good, account: "Alice" },
            { ...good, account: "a".repeat(33) },
            { ...good, account: "alice+" },
            { ...good, account: "alice+0" },
            { ...good, account: "alice+1234" },
            { ...good, account: "+3" },
            { ...good, block: 0 },
            { ...good, block: 7.5 },
            { ...good, block: "7" },
            { ...good, block: 0x1_0000_0000 },
            { ...good, count: 0 },
            { ...good, count: 1.5 },
            { ...good, count: "1" },
            { ...good, count: MOST_BILLS + 1 },
            { ...good, bill: undefined },
            { ...good, bill: { ...BILL, cpuNs: 1234567 } },
            { ...good, bill: { ...BILL, cpuNs: "12a" } },
            { ...good, bill: { ...BILL, netBytes: "-1" } },
            { ...good, bill: { ...BILL, diskAdded: "007" } },
            { ...good, bill: { ...BILL, diskRemoved: "1".repeat(21) } },
            { ...good, bill: { ...BILL, cost: "-0" } },
            { ...good, bill: { ...BILL, cost: "4.2" } },
            { ...good, bill: { cpuNs: "1", netBytes: "1", diskAdded: "1", diskRemoved: "1" } },
        ];
        for (const said of not) {
            expect(() => heardBilled(said, 1200)).not.toThrow();
            expect([JSON.stringify(said) ?? "undefined", billedHeld(1200)]).toEqual([JSON.stringify(said) ?? "undefined", []]);
        }
        expect(billedSince()).toBe(false);
        // (What it said beside is not kept: the five figures, and a cost with its sign. A long name is `#` and digits.)
        heardBilled({ ...good, more: "x", bill: { ...OTHER, credit: "999", more: 1 } }, 1200);
        heardBilled({ account: "#abcdefghijklm", block: 0xffff_ffff, count: 1, bill: BILL }, 1200);
        // (An account under another is named with `+` and its number, as a row names its sender.)
        heardBilled({ account: "alice+3", block: 7, count: 1, bill: BILL }, 1200);
        expect(billedHeld(1200)).toEqual([
            { account: "alice", block: 7, count: 1, bill: OTHER },
            { account: "#abcdefghijklm", block: 0xffff_ffff, count: 1, bill: BILL },
            { account: "alice+3", block: 7, count: 1, bill: BILL },
        ]);
        expect(billedSince()).toBe(true);
        expect(billedSince()).toBe(false);
    });
    it("OF SEVERAL BILLS of a block only their number is kept; and a block said twice is the sum, never one bill again", () => {
        noteSending(signed(), { path: "plugin" }, undefined, 1000);
        // (Several: what it says of a bill is not looked at, so a bill of no form does not refuse the count.)
        heardBilled({ account: "alice", block: 7, count: 3, bill: { cpuNs: "x" } }, 1200);
        // (And figures said beside several are whose nobody knows: not kept.)
        heardBilled({ account: "alice", block: 6, count: 2, bill: BILL }, 1200);
        heardBilled({ account: "alice", block: 8, count: 1, bill: BILL }, 1200);
        heardBilled({ account: "alice", block: 8, count: 1, bill: BILL }, 1300);
        heardBilled({ account: "bob", block: 8, count: 1, bill: OTHER }, 1300);
        // (A count has a most: it is taken at the most, and a sum stays there.)
        heardBilled({ account: "carol", block: 9, count: MOST_BILLS }, 1300);
        heardBilled({ account: "carol", block: 9, count: 2 }, 1300);
        expect(billedHeld(1300)).toEqual([
            { account: "alice", block: 7, count: 3 },
            { account: "alice", block: 6, count: 2 },
            { account: "alice", block: 8, count: 2 },
            { account: "bob", block: 8, count: 1, bill: OTHER },
            { account: "carol", block: 9, count: MOST_BILLS },
        ]);
    });
    it("it is held for a bounded time, counted from when it was heard, and a bounded number of blocks: the oldest goes first", () => {
        noteSending(signed(), { path: "plugin" }, undefined, 1000);
        heardBilled({ account: "alice", block: 1, count: 1, bill: BILL }, 1100);
        heardBilled({ account: "alice", block: 2, count: 1, bill: BILL }, 1200);
        expect(billedHeld(1100 + BILLED_FOR_MS).map((group) => group.block)).toEqual([1, 2]);
        expect(billedHeld(1100 + BILLED_FOR_MS + 1).map((group) => group.block)).toEqual([2]);
        // (A block said again is not held longer for it.)
        heardBilled({ account: "alice", block: 2, count: 1, bill: BILL }, 1300);
        expect(billedHeld(1200 + BILLED_FOR_MS + 1)).toEqual([]);
        for (let block = 10; block < 10 + MOST_BILLED + 2; ++block) heardBilled({ account: "alice", block, count: 1, bill: BILL }, 1400);
        expect(billedHeld(1400).map((group) => group.block)).toEqual(Array.from({ length: MOST_BILLED }, (_, i) => 12 + i));
    });
});

describe("which rows a block's bills are tied to", () => {
    const one = { account: "alice", block: 379, count: 1, bill: BILL };
    it("ONE BILL AND ONE ROW of that payer in that block: the row gets the bill's figures", () => {
        const row = rowIn(1, 1000, 379);
        expect(billsFor(one, [rowIn(2, 900, 378), row, rowIn(3, 1100, 380)])).toEqual([{ row, said: { billed: BILL } }]);
        // (Final is in a block too.)
        const final = rowIn(4, 1000, 379, "alice", "final");
        expect(billsFor(one, [final])).toEqual([{ row: final, said: { billed: BILL } }]);
    });
    it("ANYTHING ELSE IS NOT TOLD APART: several bills and one row, one bill and several rows; each row says how many of each, and no row gets figures", () => {
        const [a, b] = [rowIn(1, 1000, 379), rowIn(2, 1001, 379)];
        expect(billsFor({ account: "alice", block: 379, count: 3 }, [a])).toEqual([{ row: a, said: { billShared: { bills: 3, sent: 1 } } }]);
        expect(billsFor(one, [a, b])).toEqual([
            { row: a, said: { billShared: { bills: 1, sent: 2 } } },
            { row: b, said: { billShared: { bills: 1, sent: 2 } } },
        ]);
        // (Several, though figures are said beside them: whose they are nobody knows.)
        expect(billsFor({ account: "alice", block: 379, count: 2, bill: BILL }, [a])).toEqual([{ row: a, said: { billShared: { bills: 2, sent: 1 } } }]);
        // (One of several that lost its figures on the way is not one of one.)
        expect(billsFor({ account: "alice", block: 379, count: 1 }, [a])).toEqual([{ row: a, said: { billShared: { bills: 1, sent: 1 } } }]);
    });
    it("a row is of the group only if the node says it is IN that block, and its PAYER, the first action's sender, is the account", () => {
        // (Not answered; of another block; refused, though the answer names the block; another's transaction, filed here.)
        const not = [rowIn(1, 1000, 0), rowIn(2, 1000, 380), rowIn(3, 1000, 379, "alice", "block", "failed"), { ...rowIn(4, 1000, 379, "bob"), account: "alice" }];
        expect(billsFor(one, not)).toEqual([]);
        // (And none of them is counted beside the one that is.)
        const row = rowIn(5, 1000, 379);
        expect(billsFor(one, [...not, row])).toEqual([{ row, said: { billed: BILL } }]);
        // (A row filed under another name whose payer is the account is the account's transaction.)
        const filed = { ...rowIn(6, 1000, 379), account: "carol" };
        expect(billsFor(one, [filed])).toEqual([{ row: filed, said: { billed: BILL } }]);
    });
    it("only what changes is said: a row that says it already is left; one whose figures no longer hold is told so", () => {
        const billed = { ...rowIn(1, 1000, 379), billed: BILL };
        expect(billsFor(one, [billed])).toEqual([]);
        const second = rowIn(2, 1001, 379);
        expect(billsFor(one, [billed, second])).toEqual([
            { row: billed, said: { billShared: { bills: 1, sent: 2 } } },
            { row: second, said: { billShared: { bills: 1, sent: 2 } } },
        ]);
        const shared = { ...rowIn(3, 1000, 379), billShared: { bills: 2, sent: 1 } };
        expect(billsFor({ account: "alice", block: 379, count: 2 }, [shared])).toEqual([]);
        expect(billsFor({ account: "alice", block: 379, count: 3 }, [shared])).toEqual([{ row: shared, said: { billShared: { bills: 3, sent: 1 } } }]);
    });
});

const stores: [string, () => SignedStore][] = [
    ["in memory", () => memorySigned()],
    [
        "in IndexedDB",
        () => {
            vi.stubGlobal("IDBKeyRange", fakeKeyRange);
            return idbSigned(fakeIndexedDb().idb, () => undefined);
        },
    ],
];
describe.each(stores)("a bill filed on a row, %s", (_where, make) => {
    it("is on the row that is there, in place of what it said of its bill, and nothing else of the row or of the count changes", async () => {
        const store = make();
        const row = rowIn(1, 1000, 379);
        await store.put(CHAIN, row);
        const space = await store.space(CHAIN, "alice");
        expect("billed" in (await store.get(CHAIN, "alice", 1000, "n1"))! || "billShared" in (await store.get(CHAIN, "alice", 1000, "n1"))!).toBe(false);

        await store.bill(CHAIN, "alice", 1000, "n1", { billed: BILL });
        expect(await store.get(CHAIN, "alice", 1000, "n1")).toEqual({ ...row, billed: BILL });
        await store.bill(CHAIN, "alice", 1000, "n1", { billShared: { bills: 1, sent: 2 } });
        expect(await store.get(CHAIN, "alice", 1000, "n1")).toEqual({ ...row, billShared: { bills: 1, sent: 2 } });
        await store.bill(CHAIN, "alice", 1000, "n1", { billed: OTHER });
        expect(await store.get(CHAIN, "alice", 1000, "n1")).toEqual({ ...row, billed: OTHER });
        expect(await store.space(CHAIN, "alice")).toEqual(space);
        expect(await store.list(CHAIN, "alice")).toHaveLength(1);
    });
    it("no row there: nothing is written; and a row written again from its note keeps what was filed", async () => {
        const store = make();
        await store.bill(CHAIN, "alice", 1000, "n1", { billed: BILL });
        expect(await store.list(CHAIN, "alice")).toEqual([]);
        expect((await store.space(CHAIN, "alice")).bytes).toBe(0);

        const row = rowIn(1, 1000, 379);
        await store.put(CHAIN, row);
        await store.bill(CHAIN, "alice", 1000, "n1", { billed: BILL });
        await store.put(CHAIN, { ...row, answer: { ...row.answer!, level: "final" } });
        expect(await store.get(CHAIN, "alice", 1000, "n1")).toMatchObject({ billed: BILL, answer: { level: "final" } });
    });
});

describe("a row written again", () => {
    it("keeps what was filed of its bill, whichever of the two writings is kept; a row that had none has none", () => {
        const row = rowIn(1, 1000, 379);
        expect(merged({ ...row, billed: BILL }, row)).toEqual({ ...row, billed: BILL });
        expect(merged({ ...row, billShared: { bills: 2, sent: 1 } }, row)).toEqual({ ...row, billShared: { bills: 2, sent: 1 } });
        // (The later writing could not read the bytes: what is there is kept, with its bill.)
        const unread = rowOf("n1", { v: 1, at: 1000, to: "", size: 9, path: "plugin" }, undefined);
        expect(merged({ ...row, billed: BILL }, unread)).toMatchObject({ id: row.id, billed: BILL });
        expect(Object.keys(merged(row, row)).some((key) => key === "billed" || key === "billShared")).toBe(false);
    });
});

describe("the fold ties what the page holds to its rows", () => {
    it("THE BILL FIRST, THEN THE ANSWER (as it mostly comes): the fold that writes the answer files the figures on that row", async () => {
        const { store, run } = fold();
        const sent = noteSending(signed(), { path: "plugin", app: "wallet" }, undefined, 1000);
        heardBilled({ account: "alice", block: 379, count: 1, bill: BILL }, 1200);
        await run();
        expect((await store.list(CHAIN, "alice"))[0].billed).toBeUndefined();
        noteAnswered(sent, 200, reply(379), 1500);
        await run();
        const rows = await store.list(CHAIN, "alice");
        expect(rows).toHaveLength(1);
        expect(rows[0]).toMatchObject({ name: sent!.name, billed: BILL, answer: { block: { number: 379 } } });
    });
    it("THE ANSWER FIRST, THEN THE BILL: hearing it runs the fold, which files it, though no note is left to fold", async () => {
        const { store, run } = fold();
        pushed(1, 1000, 379);
        await run();
        expect(heldNotes()).toEqual([]);
        let folds = 0;
        let done: Promise<unknown> = Promise.resolve();
        setFold(() => (++folds, (done = run())));
        heardBilled({ account: "alice", block: 379, count: 1, bill: BILL }, 1600);
        await vi.waitFor(() => expect(folds).toBe(1));
        await done;
        expect((await store.list(CHAIN, "alice"))[0].billed).toEqual(BILL);
    });
    it("A SECOND TRANSACTION OF THAT BLOCK, folded later, takes the first one's figures back: both say they are not told apart", async () => {
        const { store, run } = fold();
        pushed(1, 1000, 379);
        heardBilled({ account: "alice", block: 379, count: 1, bill: BILL }, 1200);
        await run();
        expect((await store.list(CHAIN, "alice")).map((row) => row.billed)).toEqual([BILL]);
        pushed(2, 1100, 379);
        await run();
        const rows = await store.list(CHAIN, "alice");
        expect(rows.map((row) => [row.billed, row.billShared])).toEqual([
            [undefined, { bills: 1, sent: 2 }],
            [undefined, { bills: 1, sent: 2 }],
        ]);
    });
    it("each account's bills go to its own rows, and another block's row is left", async () => {
        const { store, run } = fold();
        pushed(1, 1000, 379);
        pushed(2, 1100, 380);
        pushed(3, 1200, 379, "bob");
        heardBilled({ account: "bob", block: 379, count: 1, bill: OTHER }, 1300);
        heardBilled({ account: "alice", block: 379, count: 1, bill: BILL }, 1300);
        await run();
        expect((await store.list(CHAIN, "alice")).map((row) => [row.answer?.block?.number, row.billed])).toEqual([
            [380, undefined],
            [379, BILL],
        ]);
        expect((await store.list(CHAIN, "bob")).map((row) => row.billed)).toEqual([OTHER]);
    });
    it("A ROW FILED UNDER ANOTHER NAME THAN ITS PAYER'S gets no bill: a payer's bills are tied among the rows filed under the payer, so that one bill is never put on two rows", async () => {
        const { store, run } = fold();
        // (Sent in a role: filed under alice, and the first action's sender, bob, pays. And one of bob's own, in the same block.)
        const role = noteSending(signed(1, "bob"), { path: "plugin", person: "alice" }, undefined, 1000);
        noteAnswered(role, 200, reply(379), 1500);
        pushed(2, 1100, 379, "bob");
        pushed(3, 1200, 380);
        heardBilled({ account: "bob", block: 379, count: 1, bill: OTHER }, 1300);
        heardBilled({ account: "alice", block: 380, count: 1, bill: BILL }, 1300);
        await run();
        expect((await store.list(CHAIN, "alice")).map((row) => [row.actions[0].sender, row.billed, row.billShared])).toEqual([
            ["alice", BILL, undefined],
            ["bob", undefined, undefined],
        ]);
        expect((await store.list(CHAIN, "bob")).map((row) => row.billed)).toEqual([OTHER]);
    });
    it("NOTHING IS READ FOR IT when no row was written and no bill came: a fold before a reading costs nothing more; and a bill past its time is tied to nothing", async () => {
        const { store, run } = fold();
        pushed(1, 1000, 379);
        heardBilled({ account: "alice", block: 379, count: 1, bill: BILL }, 1200);
        await run();
        const list = vi.spyOn(store, "list");
        const bill = vi.spyOn(store, "bill");
        await run();
        await run();
        expect([list.mock.calls.length, bill.mock.calls.length]).toEqual([0, 0]);
        // (A row written: looked at again, among the account's newest rows and no more; nothing changes, nothing is filed.)
        pushed(2, 1300, 381);
        await run();
        expect(list.mock.calls).toEqual([[CHAIN, "alice", { limit: BILLED_ROWS }]]);
        expect(bill.mock.calls.length).toBe(0);
        // (Past its time: the row of its block that comes now gets nothing.)
        clock = 1200 + BILLED_FOR_MS + 1;
        pushed(3, 1400, 379);
        await run();
        expect(list.mock.calls.length).toBe(1);
        expect((await store.list(CHAIN, "alice")).map((row) => [row.billed, row.billShared])).toEqual([[undefined, undefined], [undefined, undefined], [BILL, undefined]]);
    });
    it("A LOG THAT CANNOT BE READ FOR IT fails nothing: the fold's rows are written, and it says how many", async () => {
        const { store, run } = fold();
        heardBilledAfterSending();
        vi.spyOn(store, "list").mockRejectedValue(new Error("the log is being removed"));
        expect(await run()).toBe(1);
        vi.restoreAllMocks();
        expect((await store.list(CHAIN, "alice"))[0]).toMatchObject({ answer: { block: { number: 379 } } });
    });
});
/** A push in block 379 and its bill, held by this page. */
const heardBilledAfterSending = () => {
    pushed(1, 1000, 379);
    heardBilled({ account: "alice", block: 379, count: 1, bill: BILL }, 1200);
};

describe("what a page is handed", () => {
    it("the row's bill as the row has it, in a list and as the one row: the figures as digits, or that they are not told apart; a row with none says nothing of one", () => {
        const row = rowIn(1, 1000, 379);
        expect(wireOf({ ...row, billed: BILL }, "list").billed).toEqual(BILL);
        expect(wireOf({ ...row, billShared: { bills: 2, sent: 1 } }, "row").billShared).toEqual({ bills: 2, sent: 1 });
        const plain = wireOf(row, "row") as Record<string, unknown>;
        expect(["billed", "billShared"].filter((key) => key in plain)).toEqual([]);
        // (JSON on its way: no digit is lost.)
        const large = { ...BILL, cpuNs: "18446744073709551615" };
        expect(JSON.parse(JSON.stringify(wireOf({ ...row, billed: large }, "list"))).billed.cpuNs).toBe("18446744073709551615");
    });
});
