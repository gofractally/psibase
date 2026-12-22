// @vitest-environment node
// THE LOG OF WHAT WAS SENT, FOR AN ACCOUNT WHOSE NAME IS TOO LONG TO BE SPELLED IN ITS NUMBER (long names:
// packages/shared-ui/lib/account-codec.ts). Such a name is a hash of itself in a transaction's bytes, and the text of
// that number is "#" and 13 characters. A row filed by the sender its bytes name must be found by the person's name.
// (Found on a node: with a name of 24 characters the log of who was signed in was empty.)
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import type { Note } from "./signed-log";
import { toBase64 } from "./signed-log";
import { type SignedStore, filedAs, idbSigned, isApp, memorySigned, rowOf } from "./signed-rows";
import { packSignedTransaction, packTransaction } from "./transaction";

const CHAIN = "c0ffee";
/** 24 characters: the longest name there is, and one the number cannot spell. */
const LONG = "a-very-long-account-name";
const OTHER = "another-long-account-nam";
const signed = (sender: string, data: number) => {
    const tx = packTransaction([{ sender, service: "tokens", method: "transfer", data: Uint8Array.of(data) }], { expiration: 1_800_000_000n, refBlockSuffix: 0xdeadbeef, flags: 0, refBlockIndex: 7 }, []);
    return packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]);
};
const noteOf = (sent: Uint8Array, at: number, person?: string): Note => ({ v: 1, at, to: "https://transact.net.example", size: sent.length, path: "plugin", app: "wallet", bytes: toBase64(sent), ...(person ? { person } : {}) });

const stores: [string, () => SignedStore][] = [
    ["the browser's database", () => idbSigned(fakeIndexedDb().idb, () => undefined)],
    ["the store in memory", () => memorySigned()],
];

describe("an account whose name is too long to be spelled in its number", () => {
    // (Node has no IDBKeyRange: the fake's. What a browser's database does with these keys is the walk's, on a node.)
    beforeAll(() => void vi.stubGlobal("IDBKeyRange", fakeKeyRange));
    afterAll(() => void vi.unstubAllGlobals());
    it("the name is a hash in the bytes, and its number's text is not the name: the two are one key; a short name is its own", () => {
        expect(LONG).toHaveLength(24);
        const text = accountName(accountNumber(LONG));
        expect(text).toMatch(/^#[a-z2-7]{13}$/);
        expect(filedAs(LONG)).toBe(text);
        expect(filedAs(text)).toBe(text);
        expect(filedAs(OTHER)).not.toBe(text);
        expect(filedAs("alice")).toBe("alice");
        // (No account's text: its own key, as before.)
        expect(filedAs("")).toBe("");
        expect(filedAs("Not An Account")).toBe("Not An Account");
    });
    for (const [where, make] of stores)
        it(`${where}: a row filed by the sender its bytes name is found by the person's name, and handed over under that name`, async () => {
            const store = make();
            // (No page said whose it is: the plugin's push. The row is the sender's, read from the bytes.)
            const first = rowOf("aa01", noteOf(signed(LONG, 1), 1000), signed(LONG, 1));
            const text = accountName(accountNumber(LONG));
            expect(first.account).toBe(text);
            expect(first.actions.map((action) => action.sender)).toEqual([text]);
            await store.put(CHAIN, first);
            // (The sender in the bytes is this account's number: who asks by the name is handed the name there too.)
            const byName = { ...first, account: LONG, actions: first.actions.map((action) => ({ ...action, sender: LONG })) };
            expect(await store.list(CHAIN, LONG)).toEqual([byName]);
            expect(await store.get(CHAIN, LONG, 1000, "aa01")).toEqual(byName);
            // Read by the text of the number, it is the same account's, as it was filed; another long name's log is empty.
            expect(await store.list(CHAIN, text)).toEqual([first]);
            expect(await store.list(CHAIN, OTHER)).toEqual([]);
            expect(await store.get(CHAIN, OTHER, 1000, "aa01")).toBeUndefined();
            // A row a page filed BY NAME (the sign-in pages say whose it is) is the same account's: one log, newest first.
            const second = rowOf("aa02", noteOf(signed(LONG, 2), 2000, LONG), signed(LONG, 2));
            expect(second.account).toBe(LONG);
            await store.put(CHAIN, second);
            expect((await store.list(CHAIN, LONG)).map((row) => [row.name, row.account, row.actions[0]?.sender])).toEqual([
                ["aa02", LONG, LONG],
                ["aa01", LONG, LONG],
            ]);
            // The node's answer, folded later onto the first row, lands on that row and makes no second one.
            await store.put(CHAIN, { ...first, answer: { at: 1500, status: 200, level: "block", outcome: "ok" } });
            expect((await store.list(CHAIN, LONG)).map((row) => [row.name, row.answer?.status])).toEqual([
                ["aa02", undefined],
                ["aa01", 200],
            ]);
            // The oldest goes first, whichever way it was filed.
            expect(await store.trim(CHAIN, LONG, 1)).toBe(1);
            expect((await store.list(CHAIN, LONG)).map((row) => row.name)).toEqual(["aa02"]);
        });
    it("only the account asked by is spelled: another long-named sender in the same transaction stays the text of its number", async () => {
        const tx = packTransaction(
            [
                { sender: LONG, service: "tokens", method: "transfer", data: Uint8Array.of(1) },
                { sender: OTHER, service: "tokens", method: "transfer", data: Uint8Array.of(2) },
                { sender: "alice", service: "tokens", method: "transfer", data: Uint8Array.of(3) },
            ],
            { expiration: 1_800_000_000n, refBlockSuffix: 0xdeadbeef, flags: 0, refBlockIndex: 7 },
            [],
        );
        const sent = packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]);
        const store = memorySigned();
        await store.put(CHAIN, rowOf("cc01", noteOf(sent, 1000), sent));
        expect((await store.list(CHAIN, LONG))[0]?.actions.map((action) => action.sender)).toEqual([LONG, accountName(accountNumber(OTHER)), "alice"]);
    });
    for (const [where, make] of stores)
        it(`${where}: a short name's rows are where they were, and under no other key`, async () => {
            const store = make();
            const row = rowOf("bb01", noteOf(signed("alice", 3), 1000), signed("alice", 3));
            expect(row.account).toBe("alice");
            await store.put(CHAIN, row);
            expect(await store.list(CHAIN, "alice")).toEqual([row]);
            expect(await store.list(CHAIN, LONG)).toEqual([]);
        });
    for (const [where, make] of stores)
        it(`${where}: leave to read is the account's, by its name or by its number's text, and no other account's`, async () => {
            const store = make();
            const text = accountName(accountNumber(LONG));
            await store.setReader(CHAIN, LONG, "activity", true);
            expect(await store.mayRead(CHAIN, LONG, "activity")).toBe(true);
            expect(await store.mayRead(CHAIN, text, "activity")).toBe(true);
            expect(await store.mayRead(CHAIN, OTHER, "activity")).toBe(false);
            expect((await store.readers(CHAIN, text)).map((reader) => [reader.app, reader.allowed])).toEqual([["activity", true]]);
            expect((await store.reader(CHAIN, text, "activity"))?.allowed).toBe(true);
            expect(await store.readers(CHAIN, OTHER)).toEqual([]);
            // Taken back under the other spelling, it is taken back.
            await store.setReader(CHAIN, text, "activity", false);
            expect(await store.mayRead(CHAIN, LONG, "activity")).toBe(false);
            await store.forgetReader(CHAIN, LONG, "activity");
            expect(await store.readers(CHAIN, LONG)).toEqual([]);
            expect(await store.reader(CHAIN, text, "activity")).toBeUndefined();
        });
    for (const [where, make] of stores)
        it(`${where}: what the chain says was applied as a long-named account is held against that account's rows, by either text`, async () => {
            const store = make();
            const text = accountName(accountNumber(LONG));
            // A row the plugin pushed is filed by the sender in its bytes; who is signed in is asked for by name.
            const sent = signed(LONG, 1);
            const mine = rowOf("aa01", noteOf(sent, 1000), sent);
            await store.put(CHAIN, mine);
            expect(await store.sawApplied(CHAIN, LONG, mine.id, { block: 7, at: 1100 }, true)).toBe("known");
            expect((await store.list(CHAIN, LONG)).map((row) => [row.name, row.path, row.applied?.block])).toEqual([["aa01", "plugin", 7]]);
            // Another long-named account's it is not.
            expect(await store.sawApplied(CHAIN, OTHER, mine.id, { block: 7, at: 1100 }, false)).toBe("missing");
            // One this browser did not send is said ONCE, whichever text asks.
            const other = "ab".repeat(32);
            expect(await store.sawApplied(CHAIN, LONG, other, { block: 8, at: 1200 }, true)).toBe("inserted");
            expect(await store.sawApplied(CHAIN, text, other, { block: 8, at: 1200 }, true)).toBe("elsewhere");
            expect((await store.list(CHAIN, LONG)).map((row) => [row.path, row.account])).toEqual([
                ["elsewhere", LONG],
                ["plugin", LONG],
            ]);
            // THE EVENT FIRST, its row after (by name here, by the bytes' sender there): the row that said "not sent from
            // this browser" goes, and what it heard is the sent row's.
            const late = signed(LONG, 2);
            const lateRow = rowOf("aa03", noteOf(late, 3000), late);
            expect(lateRow.account).toBe(text);
            expect(await store.sawApplied(CHAIN, LONG, lateRow.id, { block: 9, at: 2900 }, true)).toBe("inserted");
            await store.put(CHAIN, lateRow);
            expect((await store.list(CHAIN, LONG)).filter((row) => row.id === lateRow.id).map((row) => [row.name, row.path, row.applied?.block])).toEqual([["aa03", "plugin", 9]]);
            // Trimmed away, its mark goes with it: heard again, it is not known.
            expect(await store.trim(CHAIN, LONG, 0)).toBe(3);
            expect(await store.sawApplied(CHAIN, text, mine.id, { block: 7, at: 1100 }, false)).toBe("missing");
        });
    it("an app's name may be as long as an account's (24 characters), and no longer", () => {
        expect(isApp("a".repeat(24))).toBe(true);
        expect(isApp("an-app-with-a-long-name1")).toBe(true);
        expect(isApp("a".repeat(25))).toBe(false);
        expect(isApp("1app")).toBe(false);
        expect(isApp("")).toBe(false);
    });
});
