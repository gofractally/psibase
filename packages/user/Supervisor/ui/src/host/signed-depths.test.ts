// @vitest-environment node
// HOW MUCH OF A TRANSACTION THE LOG KEEPS (signed-rows.ts): whole up to a bound; above it the pruned form, which
// keeps what the transaction names and its small arguments and, of a large argument, the size and the SHA-256; whole
// whatever the size where the browser keeps this storage. And what a reader is handed of each (signed-reader.ts).
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, describe, expect, it, vi } from "vitest";

import { CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";

import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import { dropHeld, heldNotes, noteAnswered, noteSending, setFold } from "./signed-log";
import { type SignedRequest, readSigned, signedWhose, wireOf } from "./signed-reader";
import { KEPT_BYTES, MOST_ACTIONS, SMALL_ARGUMENT, type SignedRow, argumentsOf, browserKeeps, foldNoted, idbSigned, memorySigned, rowOf } from "./signed-rows";
import { HOST_SIGNED_DB, HOST_SIGNED_STORE } from "./storage-keys";
import { packSignedTransaction, packTransaction } from "./transaction";

const CHAIN = "c0ffee";

/** Bytes that can be told apart: `n` of them, counting up from `from`. */
const filled = (n: number, from = 0) => Uint8Array.from({ length: n }, (_, i) => (i + from) & 0xff);
/** A signed transaction of `alice` with one action on `tokens` for each of `data`. */
const signed = (...data: Uint8Array[]) => {
    const actions = data.map((d, i) => ({ sender: "alice", service: "tokens", method: i === 0 ? "transfer" : "credit", data: d }));
    const tx = packTransaction(actions, { expiration: 1_800_000_000n, refBlockSuffix: 0xdeadbeef, flags: 0, refBlockIndex: 7 }, [{ service: 0n, data: Uint8Array.of(9) }]);
    return { tx, bytes: packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]) };
};
/** What a transaction of one action is larger by than that action's arguments. */
const AROUND = signed(new Uint8Array(0)).bytes.length;
const note = (size: number, at = 1000) => ({ v: 1 as const, at, to: "", size, path: "plugin" as const, person: "alice" });
const hex = (bytes: Uint8Array) => bytesToHex(bytes);
/** Whether two runs of bytes are the same bytes (said in one word: a megabyte compared member by member by `toEqual` takes a second). */
const same = (a: Uint8Array | undefined, b: Uint8Array) => a !== undefined && a.length === b.length && a.every((byte, i) => byte === b[i]);

afterEach(() => {
    vi.unstubAllGlobals();
    for (const [name] of heldNotes()) dropHeld(name);
});

describe("how much of a transaction a row keeps", () => {
    it("WHOLE up to the bound, to the byte: the bytes that were sent, and nothing kept twice", () => {
        const { bytes } = signed(filled(KEPT_BYTES - AROUND));
        expect(bytes.length).toBe(KEPT_BYTES);
        const row = rowOf("n", note(bytes.length), bytes);
        expect(same(row.bytes, bytes)).toBe(true);
        expect(row.pruned).toBeUndefined();
        expect(row.actions).toEqual([{ sender: "alice", service: "tokens", method: "transfer", size: KEPT_BYTES - AROUND }]);
    });
    it("PRUNED one byte above it: no bytes; the id of what was sent; every action named; a small argument as it was, a large one as its size and its SHA-256", () => {
        const [small, large] = [filled(40, 3), filled(KEPT_BYTES + 1 - AROUND, 7)];
        const one = signed(large);
        expect(one.bytes.length).toBe(KEPT_BYTES + 1);
        expect(rowOf("n", note(one.bytes.length), one.bytes)).toMatchObject({ pruned: true, id: hex(sha256(one.tx)), size: KEPT_BYTES + 1 });
        expect(rowOf("n", note(one.bytes.length), one.bytes).bytes).toBeUndefined();

        const { bytes, tx } = signed(small, large, filled(SMALL_ARGUMENT, 1), filled(SMALL_ARGUMENT + 1, 2));
        const row = rowOf("n", note(bytes.length), bytes);
        expect(row.bytes).toBeUndefined();
        expect(row).toMatchObject({ pruned: true, id: hex(sha256(tx)), size: bytes.length, actionCount: 4, claims: 1, proofs: 1 });
        expect(row.actions).toEqual([
            { sender: "alice", service: "tokens", method: "transfer", size: small.length, data: small },
            { sender: "alice", service: "tokens", method: "credit", size: large.length, hash: sha256(large) },
            // (The bound of a small argument, to the byte.)
            { sender: "alice", service: "tokens", method: "credit", size: SMALL_ARGUMENT, data: filled(SMALL_ARGUMENT, 1) },
            { sender: "alice", service: "tokens", method: "credit", size: SMALL_ARGUMENT + 1, hash: sha256(filled(SMALL_ARGUMENT + 1, 2)) },
        ]);
    });
    it("a pruned form does not hold on to the bytes it was pruned from: its arguments are copies", () => {
        const { bytes } = signed(filled(40, 3), filled(KEPT_BYTES, 7));
        const kept = rowOf("n", note(bytes.length), bytes).actions[0].data!;
        expect(kept.buffer.byteLength).toBe(40);
    });
    it("a pruned form names no more actions than any row, and keeps the arguments of those it names", () => {
        const { bytes } = signed(...Array.from({ length: MOST_ACTIONS + 2 }, (_, i) => filled(i === 0 ? KEPT_BYTES : 2, i)));
        const row = rowOf("n", note(bytes.length), bytes);
        expect(row.actionCount).toBe(MOST_ACTIONS + 2);
        expect(row.actions).toHaveLength(MOST_ACTIONS);
        expect(row.actions[MOST_ACTIONS - 1].data).toEqual(filled(2, MOST_ACTIONS - 1));
    });
    it("WHOLE WHATEVER THE SIZE where the browser keeps this storage", () => {
        const { bytes } = signed(filled(KEPT_BYTES, 7));
        const row = rowOf("n", note(bytes.length), bytes, true);
        expect(same(row.bytes, bytes)).toBe(true);
        expect(row.pruned).toBeUndefined();
        expect(row.actions[0]).toEqual({ sender: "alice", service: "tokens", method: "transfer", size: KEPT_BYTES });
    });
    it("bytes that are no transaction: kept up to the bound; above it their size and why, and no bytes", () => {
        const junk = filled(KEPT_BYTES + 1);
        const row = rowOf("n", note(junk.length), junk);
        expect(row).toMatchObject({ id: "", actions: [], size: KEPT_BYTES + 1 });
        expect(row.unread).toMatch(/not a packed/);
        expect(row.bytes).toBeUndefined();
        expect(row.pruned).toBeUndefined();
        expect(rowOf("n", note(KEPT_BYTES), junk.subarray(1)).bytes).toHaveLength(KEPT_BYTES);
    });
});

describe("whether the browser keeps this storage", () => {
    it("is what the browser says: yes, no, or not known where it has no such call or the call fails", async () => {
        vi.stubGlobal("navigator", { storage: { persisted: async () => true } });
        expect(await browserKeeps()).toBe(true);
        vi.stubGlobal("navigator", { storage: { persisted: async () => false } });
        expect(await browserKeeps()).toBe(false);
        vi.stubGlobal("navigator", { storage: {} });
        expect(await browserKeeps()).toBeUndefined();
        vi.stubGlobal("navigator", {});
        expect(await browserKeeps()).toBeUndefined();
        vi.stubGlobal("navigator", {
            storage: {
                persisted: async () => {
                    throw new Error("no");
                },
            },
        });
        expect(await browserKeeps()).toBeUndefined();
        vi.stubGlobal("navigator", { storage: { persisted: async () => "yes" } });
        expect(await browserKeeps()).toBeUndefined();
    });
    it("the fold keeps a large transaction whole only where the answer is yes: not where it is no, and not where it is not known", async () => {
        const { bytes } = signed(filled(KEPT_BYTES, 7));
        setFold(undefined);
        const folded = async (persisted: (() => Promise<unknown>) | undefined, deps: { everything?: () => Promise<boolean> } = {}) => {
            vi.stubGlobal("navigator", persisted ? { storage: { persisted } } : {});
            const store = memorySigned();
            const sent = noteSending(bytes, { path: "plugin", person: "alice" }, undefined, 1000);
            noteAnswered(sent, 0);
            await foldNoted({ chain: async () => CHAIN, store, notes: undefined, ...deps });
            dropHeld(sent!.name);
            return (await store.list(CHAIN, "alice"))[0];
        };
        expect(same((await folded(async () => true)).bytes, bytes)).toBe(true);
        expect(await folded(async () => false)).toMatchObject({ pruned: true });
        expect((await folded(async () => false)).bytes).toBeUndefined();
        expect(await folded(undefined)).toMatchObject({ pruned: true });
        // (Whoever runs the fold can say it for the browser: and a say-so that fails keeps the pruned form.)
        expect(same((await folded(async () => false, { everything: async () => true })).bytes, bytes)).toBe(true);
        expect(await folded(async () => true, { everything: async () => false })).toMatchObject({ pruned: true });
        expect(await folded(async () => true, { everything: () => Promise.reject(new Error("no")) })).toMatchObject({ pruned: true });
    });
});

describe("the arguments a row holds", () => {
    const [small, large] = [filled(40, 3), filled(SMALL_ARGUMENT + 1, 7)];
    it("a whole row's are read from its bytes; a pruned form's are its own, and none for one kept as its hash; a row with neither has none", () => {
        const { bytes } = signed(small, large);
        expect(argumentsOf(rowOf("n", note(bytes.length), bytes))).toEqual([small, large]);
        const big = signed(small, filled(KEPT_BYTES, 7));
        expect(argumentsOf(rowOf("n", note(big.bytes.length), big.bytes))).toEqual([small, undefined]);
        expect(argumentsOf(rowOf("n", note(5), undefined))).toEqual([]);
        expect(argumentsOf({ actions: [{ sender: "alice", service: "tokens", method: "credit", size: 3 }], bytes: Uint8Array.of(1, 2, 3) })).toEqual([]);
        // (A row written before the pruned form: it names its actions and holds nothing of them.)
        expect(argumentsOf({ actions: [{ sender: "alice", service: "tokens", method: "credit", size: 30000 }] })).toEqual([]);
    });
});

describe("what a reader is handed of a row", () => {
    const [small, large] = [filled(40, 3), filled(SMALL_ARGUMENT + 1, 7)];
    const whole = (() => {
        const { bytes } = signed(small, large);
        return { bytes, row: rowOf("aa000001", note(bytes.length, 10), bytes) };
    })();
    const pruned = (() => {
        const huge = filled(KEPT_BYTES, 9);
        const { bytes } = signed(small, huge);
        return { huge, row: rowOf("aa000002", note(bytes.length, 20), bytes) };
    })();
    const old: SignedRow = { v: 1, name: "aa000003", at: 30, path: "plugin", app: "", account: "alice", to: "", id: "ab".repeat(32), actions: [{ sender: "alice", service: "tokens", method: "credit", size: 30000 }], actionCount: 1, claims: 0, proofs: 1, size: 30100 };
    const names = (data?: Record<string, string>[]) => [
        { sender: "alice", service: "tokens", method: "transfer", size: small.length, ...data?.[0] },
        { sender: "alice", service: "tokens", method: "credit", size: 0, ...data?.[1] },
    ];

    it("IN A LIST: how much this device holds, and neither the bytes nor any argument nor any hash", () => {
        for (const [row, holds] of [
            [whole.row, "whole"],
            [pruned.row, "pruned"],
            [old, "names"],
        ] as const) {
            const wire = wireOf(row, "list");
            expect(wire.holds).toBe(holds);
            expect("bytes" in wire || "pruned" in wire || "v" in wire).toBe(false);
            for (const action of wire.actions) expect(Object.keys(action).sort()).toEqual(["method", "sender", "service", "size"]);
        }
    });
    it("THE ONE ROW, whole: each small argument as hex; of a large one its SHA-256; the bytes that were sent only for `whole`, and then the large argument too", () => {
        const one = wireOf(whole.row, "row");
        expect(one.holds).toBe("whole");
        expect("bytes" in one).toBe(false);
        expect(one.actions).toEqual(names([{ data: hex(small) }, { size: large.length as never, hash: hex(sha256(large)) }]));
        const all = wireOf(whole.row, "whole");
        expect(all.bytes).toBe(hex(whole.bytes));
        expect(all.actions).toEqual(names([{ data: hex(small) }, { size: large.length as never, data: hex(large) }]));
    });
    it("THE ONE ROW, pruned: the small argument as hex; of the large one the size and the SHA-256 that was kept; `whole` has no more to hand", () => {
        for (const depth of ["row", "whole"] as const) {
            const one = wireOf(pruned.row, depth);
            expect(one.holds).toBe("pruned");
            expect("bytes" in one).toBe(false);
            expect(one.actions).toEqual(names([{ data: hex(small) }, { size: pruned.huge.length as never, hash: hex(sha256(pruned.huge)) }]));
        }
    });
    it("THE ONE ROW of which only the names are held: the names", () => {
        expect(wireOf(old, "whole").actions).toEqual([{ sender: "alice", service: "tokens", method: "credit", size: 30000 }]);
        expect(wireOf(old, "whole").holds).toBe("names");
    });
    it("through the reader: a list hands none of it whatever the request says; the one row by its time and name does", async () => {
        const store = memorySigned();
        await store.put(CHAIN, whole.row);
        await store.setReader(CHAIN, "alice", "activity", true);
        const read = (request: Partial<SignedRequest>) => {
            const whose = signedWhose("activity", { app: "activity" }, "alice", { action: "signed", as: "alice", ...request });
            if (!whose.ok) throw new Error(whose.message);
            return readSigned(whose, { chain: async () => CHAIN, store: async () => store, fold: async () => undefined });
        };
        const listed = await read({ whole: true });
        expect(listed.ok && listed.rows[0]).toEqual(wireOf(whole.row, "list"));
        const one = await read({ at: 10, name: "aa000001" });
        expect(one.ok && one.rows[0]).toEqual(wireOf(whole.row, "row"));
        const all = await read({ at: 10, name: "aa000001", whole: true });
        expect(all.ok && all.rows[0]).toEqual(wireOf(whole.row, "whole"));
    });
});

describe("the page library's request for one row", () => {
    it("`whole` is the word `true` or is not there", () => {
        const request = (more: Record<string, unknown>) => ({ type: CLIENT_PLUGIN_REQUEST, channel: "page", action: "signed", id: 1, as: "alice", at: 10, name: "aa000001", ...more });
        expect(isClientPluginRequest(request({}))).toBe(true);
        expect(isClientPluginRequest(request({ whole: true }))).toBe(true);
        expect(isClientPluginRequest(request({ whole: false }))).toBe(false);
        expect(isClientPluginRequest(request({ whole: 1 }))).toBe(false);
    });
});

describe("a row as it is kept in the browser's database", () => {
    const raw = (fake: ReturnType<typeof fakeIndexedDb>, key: unknown[]) =>
        new Promise<Record<string, unknown> | undefined>((resolve, reject) => {
            const open = fake.idb.open(HOST_SIGNED_DB, 1);
            open.onerror = () => reject(open.error);
            open.onsuccess = () => {
                const got = open.result.transaction(HOST_SIGNED_STORE, "readonly").objectStore(HOST_SIGNED_STORE).get(key as IDBValidKey);
                got.onsuccess = () => resolve(got.result as Record<string, unknown> | undefined);
            };
        });
    const write = (fake: ReturnType<typeof fakeIndexedDb>, key: unknown[], value: unknown) =>
        new Promise<void>((resolve, reject) => {
            const open = fake.idb.open(HOST_SIGNED_DB, 1);
            open.onerror = () => reject(open.error);
            open.onsuccess = () => {
                const tx = open.result.transaction(HOST_SIGNED_STORE, "readwrite");
                tx.objectStore(HOST_SIGNED_STORE).put(value, key as IDBValidKey);
                tx.oncomplete = () => resolve();
            };
        });

    it("THE HASHES ARE BYTES THERE: the transaction's id as its 32 bytes, a large argument's SHA-256 as its 32; a reading gives the row that was written", async () => {
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        const fake = fakeIndexedDb();
        const store = idbSigned(fake.idb, () => undefined);
        const large = filled(KEPT_BYTES, 9);
        const { bytes, tx } = signed(filled(40, 3), large);
        const row = rowOf("aa000002", note(bytes.length, 20), bytes);
        await store.put(CHAIN, row);
        const kept = (await raw(fake, [CHAIN, "alice", 20, "aa000002"]))!;
        expect(kept.v).toBe(2);
        expect(kept.id).toEqual(sha256(tx));
        expect((kept.actions as { hash?: Uint8Array }[])[1].hash).toEqual(sha256(large));
        expect(await store.get(CHAIN, "alice", 20, "aa000002")).toEqual(row);
        expect(await store.list(CHAIN, "alice")).toEqual([row]);
        // (Bytes that could not be read have no id: no bytes of one are kept, and it reads as none.)
        const unread = rowOf("aa000003", note(3, 30), Uint8Array.of(1, 2, 3));
        await store.put(CHAIN, unread);
        expect((await raw(fake, [CHAIN, "alice", 30, "aa000003"]))!.id).toEqual(new Uint8Array(0));
        expect(await store.get(CHAIN, "alice", 30, "aa000003")).toEqual(unread);
    });
    it("a row written again is merged with the one that is kept: what was read is not lost to a writing that could not read it", async () => {
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        const fake = fakeIndexedDb();
        const store = idbSigned(fake.idb, () => undefined);
        const { bytes, tx } = signed(filled(40, 3));
        await store.put(CHAIN, rowOf("aa000001", note(bytes.length, 10), bytes));
        await store.put(CHAIN, rowOf("aa000001", { ...note(bytes.length, 10), answer: { at: 12, status: 200, level: "block", outcome: "ok" } }, undefined));
        expect(await store.get(CHAIN, "alice", 10, "aa000001")).toMatchObject({ id: hex(sha256(tx)), bytes, answer: { status: 200 } });
    });
    it("A ROW KEPT BEFORE THIS FORM (its id as text, no arguments) reads as it did", async () => {
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        const fake = fakeIndexedDb();
        const store = idbSigned(fake.idb, () => undefined);
        // (The database is made by the first use.)
        await store.list(CHAIN, "alice");
        const before: SignedRow = { v: 1, name: "aa000001", at: 10, path: "plugin", app: "wallet", account: "alice", to: "", id: "ab".repeat(32), actions: [{ sender: "alice", service: "tokens", method: "credit", size: 30000 }], actionCount: 1, claims: 0, proofs: 1, size: 30100 };
        await write(fake, [CHAIN, "alice", 10, "aa000001"], before);
        expect(await store.get(CHAIN, "alice", 10, "aa000001")).toEqual(before);
        expect(await store.list(CHAIN, "alice")).toEqual([before]);
        expect(wireOf((await store.get(CHAIN, "alice", 10, "aa000001"))!, "row")).toMatchObject({ id: "ab".repeat(32), holds: "names" });
    });
});
