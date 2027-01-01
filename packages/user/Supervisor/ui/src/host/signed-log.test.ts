// THE LOG OF WHAT THIS BROWSER SENT (signed-log.ts, signed-rows.ts): that a push is written down before it leaves,
// that the row says what the BYTES say, that a refusal and a push never answered are rows too, and that nothing of
// the log can stop a push.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { SENT_WORD } from "./sent-word";
import { ANSWER_WORDS, MOST_NOTES, NOTED_BYTES, NOTED_PROOF, type SignedPath, answerOf, heldNotes, dropHeld, noteAnswered, noteResponse, noteSending, notedNames, notesOf, readNote, replyOf, setFold } from "./signed-log";
import { KEPT_BYTES, MOST_ACTIONS, foldNoted, idDiffers, memorySigned, merged, readSent, rowOf, stateOf } from "./signed-rows";
import { HOST_SIGNED_PENDING_PREFIX, eraseHostKept, forgetHostSession } from "./storage-keys";
import { packSignedTransaction, packTransaction } from "./transaction";
import { named } from "../test/named";

const CHAIN = "c0ffee";
const ID = "ab".repeat(32);
const BLOCK = "cd".repeat(32);

/** A signed transaction of `alice`: `n` actions on `tokens`, one claim, one proof. */
const signed = (n = 1, data = Uint8Array.of(1, 2, 3), sender = "alice") => {
    const actions = Array.from({ length: n }, (_, i) => ({ sender, service: "tokens", method: i === 0 ? "transfer" : "credit", data }));
    const tx = packTransaction(named(actions), { expiration: 1_800_000_000n, flags: 0, refBlockIndex: 7, claimBudget: 0x2abc }, [{ verifier: new Uint8Array(32).fill(0xc7), data: Uint8Array.of(9) }]);
    return { tx, bytes: packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]) };
};
/**
 * The shapes of a claim, as the file of doc/consensus/claims.md has them (doc/consensus/vectors/signed-transaction.json;
 * read, not copied): `takenLonger`, a transaction with a claim whose fixed part is longer than the plain form's, which
 * a node takes; `refused`, a signed transaction with a claim no reader takes.
 */
const SHAPES = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as {
    takenLonger: { name: string; transaction: string }[];
    refused: { name: string; transaction: string; packed: string }[];
};
const bytesOf = (digits: string) => Uint8Array.from(digits.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const okReply = (level = "block") => JSON.stringify({ level, outcome: "ok", id: ID, block: { number: 379, id: BLOCK }, trace: { big: "x".repeat(5000) }, error: null });

const fold = (store = memorySigned()) => ({ store, run: () => foldNoted({ chain: async () => CHAIN, store }) });

/** This origin's localStorage for a test (the test environment has none that works): a map, and a way to make it refuse. */
const storage = () => {
    const map = new Map<string, string>();
    const s = {
        map,
        /** Whether a write is refused: by default none is. */
        refuses: (_key: string): boolean => false,
        get length() {
            return map.size;
        },
        key: (i: number) => [...map.keys()][i] ?? null,
        getItem: (key: string) => map.get(key) ?? null,
        setItem: (key: string, value: string) => {
            if (s.refuses(key)) throw new DOMException("full", "QuotaExceededError");
            map.set(key, value);
        },
        removeItem: (key: string) => void map.delete(key),
        clear: () => map.clear(),
    };
    return s;
};
let local = storage();
const before = Object.getOwnPropertyDescriptor(globalThis, "localStorage");

beforeEach(() => {
    local = storage();
    Object.defineProperty(globalThis, "localStorage", { value: local, configurable: true, writable: true });
    for (const [name] of heldNotes()) dropHeld(name);
    // (A page that was not told its chain yet: a test that needs one told says so.)
    notesOf(undefined);
    // (The fold is run by each test itself, where it looks at the notes first.)
    setFold(undefined);
});
afterEach(() => {
    vi.restoreAllMocks();
    if (before) Object.defineProperty(globalThis, "localStorage", before);
    else delete (globalThis as { localStorage?: unknown }).localStorage;
});

describe("a push is written down before it leaves", () => {
    it("the note is in the store when `noteSending` returns: the bytes, when, which push, for which app", () => {
        const { bytes } = signed();
        const sent = noteSending(bytes, { path: "plugin", app: "wallet" }, "https://transact.net.example/push_transaction?wait_for=block", 1000);
        expect(sent).toBeDefined();
        expect(notedNames()).toEqual([sent!.name]);
        const note = readNote(sent!.name)!;
        expect(note).toMatchObject({ v: 1, at: 1000, path: "plugin", app: "wallet", to: "https://transact.net.example", size: bytes.length });
        expect(note.answer).toBeUndefined();
        expect(Uint8Array.from(atob(note.bytes!), (c) => c.charCodeAt(0))).toEqual(bytes);
    });
    it("a plugin's body as a binary string is the same bytes", () => {
        const { bytes } = signed();
        const sent = noteSending(String.fromCharCode(...bytes), { path: "plugin" });
        expect(sent!.bytes).toEqual(bytes);
    });
    it("nothing to send is nothing to note", () => {
        expect(noteSending(undefined, { path: "plugin" })).toBeUndefined();
        expect(noteSending(new Uint8Array(0), { path: "plugin" })).toBeUndefined();
        expect(noteSending({ not: "bytes" }, { path: "plugin" })).toBeUndefined();
        expect(notedNames()).toEqual([]);
    });
    it("the answer is written to the same note at once: the node's word for the block, and not its trace", () => {
        const sent = noteSending(signed().bytes, { path: "plugin" }, undefined, 1000);
        noteAnswered(sent, 200, okReply(), 1500);
        const note = readNote(sent!.name)!;
        expect(note.answer).toEqual({ at: 1500, status: 200, level: "block", outcome: "ok", id: ID, block: { number: 379, id: BLOCK } });
        expect(JSON.stringify(note)).not.toContain("xxxx");
    });
    it("a transaction of more than the note's bound is noted by its size; the page that sent it still holds the bytes", () => {
        const { bytes } = signed(1, new Uint8Array(NOTED_BYTES + 1));
        const sent = noteSending(bytes, { path: "plugin" });
        const note = readNote(sent!.name)!;
        expect(note.bytes).toBeUndefined();
        expect(note.size).toBe(bytes.length);
        expect(sent!.bytes).toEqual(bytes);
    });
    it("the caller's buffer is its own afterwards: what was noted does not change with it", () => {
        const { bytes } = signed();
        const before = bytes.slice();
        const sent = noteSending(bytes, { path: "plugin" });
        bytes.fill(0);
        expect(sent!.bytes).toEqual(before);
    });
});

describe("the log never stops a push", () => {
    it("a store that refuses every write: the push is noted in this page's memory, nothing throws, and it is still folded", async () => {
        local.refuses = () => true;
        vi.spyOn(console, "warn").mockImplementation(() => undefined);
        const { bytes, tx } = signed();
        const sent = noteSending(bytes, { path: "plugin", app: "wallet" }, undefined, 1000);
        expect(sent).toBeDefined();
        expect(notedNames()).toEqual([]);
        expect(() => noteAnswered(sent, 200, okReply(), 1500)).not.toThrow();
        const { store, run } = fold();
        expect(await run()).toBe(1);
        const [row] = await store.list(CHAIN, "alice");
        expect(row.id).toBe(bytesToHex(sha256(tx)));
        expect(stateOf(row)).toBe("in-block");
    });
    it("no store at all, an answer that is not text, a response that cannot be copied: nothing throws", () => {
        Object.defineProperty(globalThis, "localStorage", {
            configurable: true,
            get: () => {
                throw new Error("denied");
            },
        });
        const sent = noteSending(signed().bytes, { path: "owner" });
        expect(sent).toBeDefined();
        expect(() => noteAnswered(sent, 200, { not: "text" })).not.toThrow();
        expect(() =>
            noteResponse(sent, {
                status: 200,
                clone: () => {
                    throw new Error("used");
                },
            }),
        ).not.toThrow();
        expect(() => noteResponse(sent, undefined)).not.toThrow();
        expect(() => noteAnswered(undefined, 200, "")).not.toThrow();
    });
    it("a `fetch`'s answer is read from a copy, and written when it has been read", async () => {
        const sent = noteSending(signed().bytes, { path: "owner" }, undefined, 1000);
        const res = new Response(okReply(), { status: 200 });
        noteResponse(sent, res);
        // (The caller reads the answer itself, afterwards.)
        expect(((await res.json()) as { outcome: string }).outcome).toBe("ok");
        await new Promise((r) => setTimeout(r, 0));
        expect(readNote(sent!.name)!.answer).toMatchObject({ status: 200, level: "block", block: { number: 379 } });
    });
    it("a fold that fails is said once and the note stays for the next", async () => {
        const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
        setFold(async () => {
            throw new Error("the database is gone");
        });
        const sent = noteSending(signed().bytes, { path: "plugin" });
        noteAnswered(sent, 200, okReply());
        await new Promise((r) => setTimeout(r, 0));
        expect(notedNames()).toEqual([sent!.name]);
        expect(warn).toHaveBeenCalled();
    });
    it("the notes are bounded: a store that fills drops the oldest and keeps the new one", () => {
        // (Room for three notes.)
        local.refuses = (key) => !local.map.has(key) && local.map.size >= 3;
        vi.spyOn(console, "warn").mockImplementation(() => undefined);
        const names = [1, 2, 3, 4].map((at) => noteSending(signed().bytes, { path: "plugin" }, undefined, at)!.name);
        const kept = notedNames();
        expect(kept).toContain(names[3]);
        expect(kept).not.toContain(names[0]);
        expect(MOST_NOTES).toBeGreaterThan(8);
    });
});

describe("the row says what the bytes say", () => {
    it("the id is the SHA-256 of the packed transaction; the actions, the reference block, the claims and the proofs are read from it", () => {
        const { bytes, tx } = signed(2);
        const read = readSent(bytes);
        expect(read.id).toBe(bytesToHex(sha256(tx)));
        expect(read.actions).toEqual([
            { sender: "alice", service: "tokens", method: "transfer", size: 3 },
            { sender: "alice", service: "tokens", method: "credit", size: 3 },
        ]);
        expect(read.actionCount).toBe(2);
        expect(read.tapos).toEqual({ expiration: 1_800_000_000, flags: 0, refBlockIndex: 7, claimBudget: 0x2abc });
        expect(read.claims).toBe(1);
        expect(read.proofs).toBe(1);
    });
    it("A CLAIM WITH A LONGER FIXED PART, WHICH A NODE TAKES, IS A ROW THAT IS READ: every case of `takenLonger`; its id is of the bytes as they were sent", () => {
        for (const c of SHAPES.takenLonger) {
            const tx = bytesOf(c.transaction);
            const sent = packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]);
            const read = readSent(sent);
            expect([read.id, read.actions, read.actionCount, read.claims, read.proofs], c.name).toEqual([bytesToHex(sha256(tx)), [{ sender: "alice", service: "tokens", method: "credit", size: 5 }], 1, 1, 1]);
            const row = rowOf("n", { v: 1, at: 1, to: "", size: sent.length, path: "plugin", app: "wallet" }, sent);
            expect([row.unread, row.id, row.account, row.bytes], c.name).toEqual([undefined, read.id, "alice", sent]);
        }
    });
    it("A CLAIM NO READER TAKES, the form before the whole hash among them, IS A ROW ALL THE SAME, WITH WHY: every case of `refused`; no id, no action", () => {
        for (const c of SHAPES.refused) {
            const sent = bytesOf(c.packed);
            expect(() => readSent(sent), c.name).toThrow(/^not a packed transaction$/);
            const row = rowOf("n", { v: 1, at: 1, to: "", size: sent.length, path: "plugin", app: "wallet" }, sent);
            expect([row.unread, row.id, row.actions, row.claims, row.bytes], c.name).toEqual(["not a packed transaction", "", [], 0, sent]);
        }
    });
    it("it is filed under the first action's sender, unless the sender of the push names the person", () => {
        const { bytes } = signed(1, Uint8Array.of(1), "team");
        expect(rowOf("n", { v: 1, at: 1, to: "", size: bytes.length, path: "pre-approved" }, bytes).account).toBe("team");
        expect(rowOf("n", { v: 1, at: 1, to: "", size: bytes.length, path: "pre-approved", person: "alice", as: "team" }, bytes)).toMatchObject({ account: "alice", as: "team" });
    });
    it("a transaction of many actions names the first of them and says how many there were", () => {
        const read = readSent(signed(MOST_ACTIONS + 5).bytes);
        expect(read.actions.length).toBe(MOST_ACTIONS);
        expect(read.actionCount).toBe(MOST_ACTIONS + 5);
    });
    it("bytes that are no transaction are a row all the same: no id, no actions, and why", () => {
        const junk = Uint8Array.of(1, 2, 3, 4, 5);
        const row = rowOf("n", { v: 1, at: 1, to: "", size: 5, path: "plugin", app: "wallet" }, junk);
        expect(row).toMatchObject({ id: "", actions: [], account: "", app: "wallet", size: 5 });
        expect(row.unread).toMatch(/not a packed/);
        expect(row.bytes).toEqual(junk);
    });
    it("the bytes are kept up to a bound; above it the row keeps what was read and the size", () => {
        const { bytes, tx } = signed(1, new Uint8Array(KEPT_BYTES));
        const row = rowOf("n", { v: 1, at: 1, to: "", size: bytes.length, path: "plugin" }, bytes);
        expect(row.bytes).toBeUndefined();
        expect(row.id).toBe(bytesToHex(sha256(tx)));
        expect(row.size).toBe(bytes.length);
    });
});

describe("what the node answered is its word", () => {
    it("in a block, final, accepted, not in: by the reply's level and outcome", () => {
        const state = (status: number, body: string) => stateOf({ answer: answerOf(status, body, 1) });
        expect(stateOf({})).toBe("sent");
        expect(state(200, okReply("block"))).toBe("in-block");
        expect(state(200, okReply("final"))).toBe("final");
        expect(state(200, JSON.stringify({ level: "speculative", outcome: "ok", id: ID, head: { number: 378, id: BLOCK } }))).toBe("accepted");
        expect(state(200, JSON.stringify({ level: "block", outcome: "ok", id: ID }))).toBe("accepted");
        expect(state(200, JSON.stringify({ level: "block", outcome: "expired", id: ID, error: "the transaction expired" }))).toBe("not-in");
        expect(state(200, JSON.stringify({ level: "block", outcome: "failed", id: ID, block: { number: 379, id: BLOCK }, error: "insufficient balance" }))).toBe("not-in");
        expect(state(500, "boom")).toBe("not-in");
        // The node ended the wait itself: nothing is confirmed either way, and the row does not say "not in".
        expect(state(503, JSON.stringify({ outcome: "wait_ended", error: "the node is stopping" }))).toBe("unknown");
        expect(state(503, JSON.stringify({ outcome: "lost", error: "the block was not kept" }))).toBe("unknown");
        expect(stateOf({ answer: answerOf(0, undefined, 1) })).toBe("sent");
    });
    it("a refusal (status 500) keeps who refused, which action, and the words", () => {
        const refusal = { cause: "service", text: "insufficient balance", error: { trxId: ID, actionIndex: 1, service: "tokens", method: "transfer", bytes: "00" } };
        expect(answerOf(500, JSON.stringify(refusal), 7)).toEqual({ at: 7, status: 500, error: "insufficient balance", cause: "service", action: { index: 1, service: "tokens", method: "transfer" } });
        // The same object inside a reply whose trial failed.
        expect(answerOf(200, JSON.stringify({ level: "block", outcome: "trial_failed", id: ID, error: "insufficient balance", refusal }), 7)).toMatchObject({ outcome: "trial_failed", cause: "service", action: { index: 1 } });
    });
    it("an answer that is not the reply is its words, bounded; a block or an id of another form is not taken", () => {
        expect(answerOf(502, "Bad Gateway", 1)).toEqual({ at: 1, status: 502, error: "Bad Gateway" });
        expect(answerOf(500, "x".repeat(5000), 1).error?.length).toBe(ANSWER_WORDS);
        expect(answerOf(200, JSON.stringify({ level: "block", outcome: "ok", id: "nope", block: { number: -1, id: BLOCK } }), 1)).toEqual({ at: 1, status: 200, level: "block", outcome: "ok" });
        expect(answerOf(200, new TextEncoder().encode(okReply()), 1).block).toEqual({ number: 379, id: BLOCK });
        expect(answerOf(200, "[1,2]", 1)).toEqual({ at: 1, status: 200, error: "[1,2]" });
    });
    it("the node naming another transaction than the one sent is seen", () => {
        const { bytes, tx } = signed();
        const row = rowOf("n", { v: 1, at: 1, to: "", size: bytes.length, path: "plugin", answer: answerOf(200, okReply(), 2) }, bytes);
        expect(idDiffers(row)).toBe(true);
        const same = { ...row, answer: { ...row.answer!, id: bytesToHex(sha256(tx)) } };
        expect(idDiffers(same)).toBe(false);
        expect(idDiffers({ id: "", answer: row.answer })).toBe(false);
    });
});

describe("the node's proof is carried, not read", () => {
    /** A reply's `proof` member in the node's form. Nothing here checks one: that is the fold's (signed-proof.test.ts). */
    const PROOF = { place: 0, leaves: 1, subjective: ["0102"], siblings: "", proofHash: "AB".repeat(32), header: "CD".repeat(40) };
    const proofReply = (proof: unknown, more: Record<string, unknown> = {}) =>
        JSON.stringify({ level: "block", outcome: "ok", id: ID, block: { number: 379, id: BLOCK }, trace: null, error: null, refusal: null, proof, ...more });
    /** What a reply carries beside the node's word. */
    const carried = (status: number, body: unknown) => {
        const { answer: _answer, ...beside } = replyOf(status, body, 1);
        return beside;
    };
    /** What the note of a push carries now. */
    const inNote = (name: string) => {
        const { proof, proofOver } = readNote(name)!;
        return { ...(proof !== undefined ? { proof } : {}), ...(proofOver !== undefined ? { proofOver } : {}) };
    };

    it("the reply's `proof` is in the note as it came, beside the node's word and not in it", () => {
        const sent = noteSending(signed().bytes, { path: "plugin" }, undefined, 1000);
        noteAnswered(sent, 200, proofReply(PROOF), 1500);
        const note = readNote(sent!.name)!;
        expect(note.proof).toEqual(PROOF);
        expect(note.answer).toEqual({ at: 1500, status: 200, level: "block", outcome: "ok", id: ID, block: { number: 379, id: BLOCK } });
    });
    it("whatever it is, and at whatever level: nothing of it is judged here", () => {
        for (const proof of [{ place: "x", later: [1, { deep: null }] }, "a word", 7, false, [1, 2]])
            expect(carried(200, proofReply(proof, { level: "speculative", block: null })), JSON.stringify(proof)).toEqual({ proof });
    });
    it("no proof, a proof that is null, an answer that is not a reply: nothing is carried", () => {
        expect([carried(200, okReply()), carried(200, proofReply(null)), carried(500, "boom"), carried(0, undefined)]).toEqual([{}, {}, {}, {}]);
    });
    it("bounded: a proof of exactly the most characters is kept; one character more is not, and what is carried says that one was given", () => {
        const ofText = (characters: number) => ({ ...PROOF, header: "0".repeat(characters - JSON.stringify({ ...PROOF, header: "" }).length) });
        const [most, over] = [ofText(NOTED_PROOF), ofText(NOTED_PROOF + 1)];
        if (JSON.stringify(most).length !== NOTED_PROOF) throw new Error("the proof made for this test has not the most characters");
        expect(carried(200, proofReply(most))).toEqual({ proof: most });
        expect(carried(200, proofReply(over))).toEqual({ proofOver: NOTED_PROOF + 1 });
    });
    it("a later answer to the same push: what the earlier one carried is not kept as the later one's", () => {
        const sent = noteSending(signed().bytes, { path: "plugin" }, undefined, 1000);
        const after = [proofReply({ ...PROOF, header: "0".repeat(NOTED_PROOF) }), proofReply(PROOF), okReply()].map((body, i) => {
            noteAnswered(sent, 200, body, 1500 + i);
            return inNote(sent!.name);
        });
        expect(after).toEqual([{ proofOver: expect.any(Number) }, { proof: PROOF }, {}]);
    });
    it("a `proof` too deep to be written again: nothing throws, and what is carried says that one was given", () => {
        const deep = 200_000;
        const body = `{"level":"block","outcome":"ok","proof":${"[".repeat(deep)}${"]".repeat(deep)}}`;
        const noted = (() => {
            try {
                return replyOf(200, body, 1);
            } catch (e) {
                return `thrown: ${String(e)}`;
            }
        })();
        expect(noted).toEqual({ answer: { at: 1, status: 200, level: "block", outcome: "ok" }, proofOver: 0 });
    });
    it("the seam reads none of it: noting a push and an answer with a proof loads neither psio, nor the hash library, nor the check, nor the rows", async () => {
        const loaded: string[] = [];
        const watched = { "./inclusion-proof": "the check", "./signed-rows": "the rows", "@noble/hashes/sha256": "the hash library", "../../../../../../external/psio/js/src/index": "psio" };
        for (const [path, name] of Object.entries(watched))
            vi.doMock(path, async (original) => {
                loaded.push(name);
                return await original();
            });
        vi.resetModules();
        try {
            const seam = await import("./signed-log");
            seam.setFold(undefined);
            const sent = seam.noteSending(signed().bytes, { path: "plugin" }, undefined, 1000);
            seam.noteAnswered(sent, 200, proofReply(PROOF), 1500);
            expect({ carried: seam.readNote(sent!.name)?.proof, loaded }).toEqual({ carried: PROOF, loaded: [] });
        } finally {
            for (const path of Object.keys(watched)) vi.doUnmock(path);
            vi.resetModules();
        }
    });
});

describe("notes become rows", () => {
    it("a push and its answer: one row, filed under the account, and the note is gone", async () => {
        const { bytes, tx } = signed();
        const sent = noteSending(bytes, { path: "plugin", app: "wallet" }, "https://transact.net.example/push_transaction", 1000);
        noteAnswered(sent, 200, okReply(), 1500);
        const { store, run } = fold();
        expect(await run()).toBe(1);
        expect(notedNames()).toEqual([]);
        const rows = await store.list(CHAIN, "alice");
        expect(rows).toHaveLength(1);
        expect(rows[0]).toMatchObject({ name: sent!.name, at: 1000, path: "plugin", app: "wallet", account: "alice", to: "https://transact.net.example", id: bytesToHex(sha256(tx)), claims: 1, proofs: 1 });
        expect(rows[0].bytes).toEqual(bytes);
        expect(rows[0].answer?.block).toEqual({ number: 379, id: BLOCK });
        expect(await store.list(CHAIN, "bob")).toEqual([]);
        expect(await store.list("beef", "alice")).toEqual([]);
        expect(rows[0].shell).toBeUndefined();
    });
    it("a push for an app shown inside Home: the row names the app, and Home as the page that showed it", async () => {
        const sent = noteSending(signed().bytes, { path: "plugin", app: "appstore", shell: "home" }, undefined, 1000);
        expect(readNote(sent!.name)).toMatchObject({ app: "appstore", shell: "home" });
        const { store, run } = fold();
        await run();
        expect((await store.list(CHAIN, "alice"))[0]).toMatchObject({ app: "appstore", shell: "home" });
        // (An app at its own address shows itself: nothing more is said.)
        const own = noteSending(signed().bytes, { path: "plugin", app: "wallet", shell: "wallet" }, undefined, 2000);
        expect(readNote(own!.name)?.shell).toBeUndefined();
    });
    it("A PAGE THAT ENDED BEFORE THE ANSWER leaves `sent, outcome not known`: the note another page finds is folded as it is", async () => {
        const { bytes } = signed();
        // (The page that sent it knew its chain, as every page that pushes does.)
        notesOf(CHAIN);
        const sent = noteSending(bytes, { path: "plugin", app: "wallet" }, undefined, 1000);
        // (The page is gone: nothing of it is in memory.)
        dropHeld(sent!.name);
        const { store, run } = fold();
        expect(await run()).toBe(1);
        const [row] = await store.list(CHAIN, "alice");
        expect(row.answer).toBeUndefined();
        expect(stateOf(row)).toBe("sent");
        expect(row.actions[0]).toMatchObject({ service: "tokens", method: "transfer" });
    });
    it("an answer that comes after the first folding is written to the same row", async () => {
        const sent = noteSending(signed().bytes, { path: "plugin" }, undefined, 1000);
        const { store, run } = fold();
        await run();
        expect(stateOf((await store.list(CHAIN, "alice"))[0])).toBe("sent");
        noteAnswered(sent, 200, okReply("final"), 9000);
        await run();
        const rows = await store.list(CHAIN, "alice");
        expect(rows).toHaveLength(1);
        expect(stateOf(rows[0])).toBe("final");
    });
    it("a refused push is a row", async () => {
        const sent = noteSending(signed().bytes, { path: "plugin", app: "wallet" }, undefined, 1000);
        noteAnswered(sent, 500, JSON.stringify({ cause: "service", text: "insufficient balance", error: { actionIndex: 0, service: "tokens", method: "transfer", bytes: "" } }), 1100);
        const { store, run } = fold();
        await run();
        const [row] = await store.list(CHAIN, "alice");
        expect(stateOf(row)).toBe("not-in");
        expect(row.answer).toMatchObject({ status: 500, error: "insufficient balance", cause: "service" });
    });
    it("a large transaction folded after its page ended keeps its size and says the bytes were not kept", async () => {
        const { bytes } = signed(1, new Uint8Array(NOTED_BYTES + 1));
        notesOf(CHAIN);
        const sent = noteSending(bytes, { path: "plugin", person: "alice" }, undefined, 1000);
        dropHeld(sent!.name);
        const { store, run } = fold();
        await run();
        const [row] = await store.list(CHAIN, "alice");
        expect(row).toMatchObject({ id: "", size: bytes.length });
        expect(row.unread).toMatch(/not kept/);
    });
    it("what was read of a transaction is not lost to a later writing that could not read it, nor an answer to one that has none", () => {
        const { bytes } = signed();
        const read = rowOf("n", { v: 1, at: 1, to: "", size: bytes.length, path: "plugin", app: "wallet" }, bytes);
        const late = rowOf("n", { v: 1, at: 1, to: "", size: bytes.length, path: "plugin", person: "alice", answer: answerOf(200, okReply(), 5) }, undefined);
        const both = merged(read, late);
        expect(both.id).toBe(read.id);
        expect(both.answer?.block?.number).toBe(379);
        expect(both.app).toBe("wallet");
        expect(merged({ ...read, answer: late.answer }, read).answer).toEqual(late.answer);
        expect(merged(undefined, read)).toBe(read);
    });
    it("what is in the store under the log's prefix and is not a note is removed, not folded for ever", async () => {
        localStorage.setItem(`${HOST_SIGNED_PENDING_PREFIX}junk`, "{not json");
        localStorage.setItem("unrelated", "1");
        const { store, run } = fold();
        expect(await run()).toBe(0);
        expect(notedNames()).toEqual([]);
        expect(localStorage.getItem("unrelated")).toBe("1");
        expect(await store.list(CHAIN, "")).toEqual([]);
    });
    it("the newest come first, a reading is bounded, and `before` pages back", async () => {
        const store = memorySigned();
        for (const at of [10, 20, 30, 40]) await store.put(CHAIN, rowOf(`n${at}`, { v: 1, at, to: "", size: 1, path: "plugin", person: "alice" }, undefined));
        expect((await store.list(CHAIN, "alice")).map((r) => r.at)).toEqual([40, 30, 20, 10]);
        expect((await store.list(CHAIN, "alice", { limit: 2 })).map((r) => r.at)).toEqual([40, 30]);
        expect((await store.list(CHAIN, "alice", { before: 30, limit: 2 })).map((r) => r.at)).toEqual([20, 10]);
        expect(await store.get(CHAIN, "alice", 20, "n20")).toMatchObject({ at: 20 });
        expect(await store.get(CHAIN, "alice", 20, "other")).toBeUndefined();
    });
    it("an account's rows are bounded: the oldest go", async () => {
        for (const at of [1, 2, 3, 4, 5]) noteAnswered(noteSending(signed().bytes, { path: "plugin" }, undefined, at), 200, okReply(), at + 1);
        const store = memorySigned();
        await foldNoted({ chain: async () => CHAIN, store, most: 3 });
        expect((await store.list(CHAIN, "alice")).map((r) => r.at)).toEqual([5, 4, 3]);
    });
});

describe("a note is of one chain", () => {
    /** A note as another page left it in the store: of `chain`, or naming none. */
    const left = (name: string, at: number, chain?: string) => {
        const { bytes } = signed();
        localStorage.setItem(
            `${HOST_SIGNED_PENDING_PREFIX}${name}`,
            JSON.stringify({ v: 1, at, to: "", size: bytes.length, path: "plugin", app: "wallet", bytes: btoa(String.fromCharCode(...bytes)), ...(chain === undefined ? {} : { chain }) }),
        );
    };
    it("THE FOLD TAKES ONLY THE NOTES OF THE CHAIN IT IS ON: one of another chain, and one that names none, is neither filed nor removed", async () => {
        left("other", 1000, "beef");
        left("here", 2000, CHAIN);
        left("unnamed", 3000);
        const { store, run } = fold();
        // FAULT (the fold files every waiting note under the chain it is on, as it did): red here, 3.
        expect(await run()).toBe(1);
        expect((await store.list(CHAIN, "alice")).map((r) => r.name)).toEqual(["here"]);
        // FAULT (a note is filed under the chain IT names, whatever chain the fold is on): red here, a row of a chain nobody is on.
        expect(await store.list("beef", "alice")).toEqual([]);
        // FAULT (a note that is not taken is removed, as what is not a note is): red here, none left.
        expect(notedNames()).toEqual(["other", "unnamed"]);
        // (They are still notes, as they were written: the erasing the person asks for removes them, nothing else does.)
        expect(readNote("other")).toMatchObject({ at: 1000, chain: "beef" });
    });
    it("A PAGE THAT WAS TOLD ITS CHAIN NAMES IT IN THE NOTE BEFORE THE PUSH LEAVES; a note of before it was told names it from its next writing", () => {
        const early = noteSending(signed().bytes, { path: "plugin" }, undefined, 1000);
        expect(readNote(early!.name)?.chain).toBeUndefined();
        notesOf(CHAIN);
        const sent = noteSending(signed().bytes, { path: "plugin" }, undefined, 2000);
        // FAULT (`noteSending` writes no chain): red here.
        expect(readNote(sent!.name)?.chain).toBe(CHAIN);
        noteAnswered(early, 200, okReply(), 1500);
        // FAULT (the telling does not reach the notes this page still holds): red here.
        expect(readNote(early!.name)?.chain).toBe(CHAIN);
    });
    it("A NOTE THIS PAGE WROTE BEFORE IT WAS TOLD ITS CHAIN IS OF THE CHAIN THIS PAGE IS ON: its own fold files it", async () => {
        const sent = noteSending(signed().bytes, { path: "plugin" }, undefined, 1000);
        expect(readNote(sent!.name)?.chain).toBeUndefined();
        const { store, run } = fold();
        // FAULT (the fold asks every note for a chain, this page's own too): red here, 0.
        expect(await run()).toBe(1);
        expect(await store.list(CHAIN, "alice")).toHaveLength(1);
        expect(notedNames()).toEqual([]);
        // ITS ANSWER, WRITTEN AFTER THAT FOLD (and after the page stopped holding the note's bytes): the note names
        // the chain, and the next fold writes the answer to the row.
        noteAnswered(sent, 200, okReply("final"), 9000);
        // FAULT (the fold takes this page's note and does not say its chain on it): red here, undefined.
        expect(readNote(sent!.name)?.chain).toBe(CHAIN);
        await run();
        expect((await store.list(CHAIN, "alice")).map(stateOf)).toEqual(["final"]);
    });
});

describe("who may read", () => {
    it("nobody until the person gives an app leave; the leave is per network, account and app, and can be taken back", async () => {
        const store = memorySigned();
        expect(await store.mayRead(CHAIN, "alice", "activity")).toBe(false);
        await store.setReader(CHAIN, "alice", "activity", true);
        expect(await store.mayRead(CHAIN, "alice", "activity")).toBe(true);
        expect(await store.mayRead(CHAIN, "bob", "activity")).toBe(false);
        expect(await store.mayRead("beef", "alice", "activity")).toBe(false);
        expect(await store.mayRead(CHAIN, "alice", "wallet")).toBe(false);
        expect((await store.readers(CHAIN, "alice")).map((r) => [r.app, r.allowed])).toEqual([["activity", true]]);
        await store.setReader(CHAIN, "alice", "activity", false);
        expect(await store.mayRead(CHAIN, "alice", "activity")).toBe(false);
        await expect(store.setReader(CHAIN, "alice", "Not An App", true)).rejects.toThrow(/not an app/);
    });
    it("an app that asked has a line, with leave or without; one that never asked has none", async () => {
        const store = memorySigned();
        expect(await store.reader(CHAIN, "alice", "activity")).toBeUndefined();
        expect(await store.readers(CHAIN, "alice")).toEqual([]);
        // Asked, and the person said no: listed, and reads nothing.
        await store.setReader(CHAIN, "alice", "wallet", false);
        await store.setReader(CHAIN, "alice", "activity", true);
        expect((await store.readers(CHAIN, "alice")).map((r) => [r.app, r.allowed])).toEqual([["activity", true], ["wallet", false]]);
        expect(await store.reader(CHAIN, "alice", "wallet")).toMatchObject({ app: "wallet", allowed: false });
        expect(await store.mayRead(CHAIN, "alice", "wallet")).toBe(false);
        // Taken back: the line stays, and says no.
        await store.setReader(CHAIN, "alice", "activity", false);
        expect(await store.reader(CHAIN, "alice", "activity")).toMatchObject({ allowed: false });
        // Forgotten: as if it never asked.
        await store.forgetReader(CHAIN, "alice", "activity");
        expect(await store.reader(CHAIN, "alice", "activity")).toBeUndefined();
        expect((await store.readers(CHAIN, "alice")).map((r) => r.app)).toEqual(["wallet"]);
    });
    it("leave given again keeps its time; a no is written with the time each time", async () => {
        vi.useFakeTimers();
        try {
            const store = memorySigned();
            vi.setSystemTime(1000);
            await store.setReader(CHAIN, "alice", "activity", true);
            vi.setSystemTime(2000);
            await store.setReader(CHAIN, "alice", "activity", true);
            expect((await store.reader(CHAIN, "alice", "activity"))?.at).toBe(1000);
            vi.setSystemTime(3000);
            await store.setReader(CHAIN, "alice", "activity", false);
            vi.setSystemTime(4000);
            await store.setReader(CHAIN, "alice", "activity", false);
            expect((await store.reader(CHAIN, "alice", "activity"))?.at).toBe(4000);
            vi.setSystemTime(5000);
            await store.setReader(CHAIN, "alice", "activity", true);
            expect(await store.reader(CHAIN, "alice", "activity")).toEqual({ app: "activity", allowed: true, at: 5000 });
        } finally {
            vi.useRealTimers();
        }
    });
    it("every writing of a line is said to who watches, until they stop", async () => {
        const store = memorySigned();
        let told = 0;
        const stop = store.watch(() => void ++told);
        await store.setReader(CHAIN, "alice", "activity", true);
        await store.setReader(CHAIN, "alice", "activity", false);
        await store.forgetReader(CHAIN, "alice", "activity");
        expect(told).toBe(3);
        stop();
        await store.setReader(CHAIN, "alice", "activity", true);
        expect(told).toBe(3);
    });
});

describe("what removes the log", () => {
    it("the erasing the person asks for removes the notes too; what goes at a sign-out, or with a network that is another chain now, leaves them (they are the person's)", async () => {
        noteSending(signed().bytes, { path: "plugin", app: "wallet" });
        await forgetHostSession();
        expect(notedNames()).toHaveLength(1);
        await eraseHostKept();
        expect(notedNames()).toEqual([]);
    });
});

describe("the seam says to the dock that a transaction is handed to the network (sent-word.ts)", () => {
    const SUPERVISOR = "https://supervisor.psibase.example";
    const HOME = "https://home.psibase.example";
    const topWas = Object.getOwnPropertyDescriptor(window, "top");
    const originWas = Object.getOwnPropertyDescriptor(window, "origin");
    const aboveWas = Object.getOwnPropertyDescriptor(window.location, "ancestorOrigins");
    /**
     * This document as a frame of the supervisor's whose parent, at the top, is the dock's page. Returns what was
     * posted to that page. `post`: what the page's `postMessage` does in place of keeping it.
     */
    const underTheDock = (post?: () => void) => {
        const posted: { message: unknown; target: string }[] = [];
        const keep = (message: unknown, target: string) => void posted.push({ message, target });
        Object.defineProperty(window, "top", { configurable: true, value: { postMessage: post ?? keep } });
        Object.defineProperty(window, "origin", { configurable: true, value: SUPERVISOR });
        Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: [HOME] });
        return posted;
    };
    afterEach(() => {
        vi.useRealTimers();
        if (topWas) Object.defineProperty(window, "top", topWas);
        else delete (window as unknown as { top?: unknown }).top;
        if (originWas) Object.defineProperty(window, "origin", originWas);
        if (aboveWas) Object.defineProperty(window.location, "ancestorOrigins", aboveWas);
        else delete (window.location as unknown as { ancestorOrigins?: unknown }).ancestorOrigins;
    });
    /** Every path a push is noted under (a new one does not compile until it stands here). */
    const PATHS: Record<SignedPath, true> = { plugin: true, "pre-approved": true, prepared: true, owner: true, "key-roots": true };

    it("EVERY PATH SAYS IT, ONCE FOR EACH PUSH: the one action sent unsigned in a role too (it goes out as the account acted as)", () => {
        const posted = underTheDock();
        const paths = Object.keys(PATHS) as SignedPath[];
        expect(paths).toHaveLength(5);
        for (const [i, path] of paths.entries()) {
            noteSending(signed().bytes, { path }, undefined, 1000 + i);
            expect(posted, path).toHaveLength(i + 1);
        }
        expect(posted).toEqual(paths.map(() => ({ message: { type: SENT_WORD }, target: HOME })));
    });
    it("A BACKGROUND SEND'S WORD SAYS SO, and names nothing else the seam was given", () => {
        const posted = underTheDock();
        noteSending(signed().bytes, { path: "plugin", app: "wallet", shell: "home", person: "alice", as: "bob", background: true, words: "pay bob" }, undefined, 1000);
        expect(posted.map((p) => p.message)).toStrictEqual([{ type: SENT_WORD, background: true }]);
    });
    it("A STORE THAT CANNOT BE WRITTEN: the word is said before the store is tried, and `noteSending` answers as before", () => {
        const posted = underTheDock();
        vi.spyOn(console, "warn").mockImplementation(() => undefined);
        /** How many words the dock had been handed at each try of a write. */
        const saidByThen: number[] = [];
        local.refuses = () => {
            saidByThen.push(posted.length);
            return true;
        };
        const { bytes } = signed();
        const sent = noteSending(bytes, { path: "plugin", app: "wallet" }, undefined, 1000);
        expect(posted).toHaveLength(1);
        expect(saidByThen.length).toBeGreaterThan(0);
        expect(saidByThen[0]).toBe(1);
        // (As before: held in this page's memory, nothing in the store.)
        expect(sent?.bytes).toEqual(bytes);
        expect(heldNotes().map(([name]) => name)).toEqual([sent!.name]);
        expect(notedNames()).toEqual([]);
    });
    it("A POST THAT THROWS: `noteSending` does not throw, and the note is written", () => {
        underTheDock(() => {
            throw new Error("the top window does not take it");
        });
        vi.spyOn(console, "warn").mockImplementation(() => undefined);
        const noted = (() => {
            try {
                return noteSending(signed().bytes, { path: "plugin" }, undefined, 1000);
            } catch (e) {
                return `thrown: ${String(e)}`;
            }
        })();
        expect(typeof noted).toBe("object");
        const name = (noted as { name: string }).name;
        expect(notedNames()).toEqual([name]);
        expect(readNote(name)).toMatchObject({ at: 1000, path: "plugin" });
    });
    it("NOTHING TO SEND: nothing is said", () => {
        const posted = underTheDock();
        for (const body of [undefined, new Uint8Array(0), "", { not: "bytes" }]) expect(noteSending(body, { path: "plugin" })).toBeUndefined();
        expect(posted).toEqual([]);
    });
    it("SAID AT ONCE: the dock has the word when `noteSending` returns, and no timer waits", () => {
        vi.useFakeTimers();
        const posted = underTheDock();
        noteSending(signed().bytes, { path: "plugin" }, undefined, 1000);
        expect(vi.getTimerCount()).toBe(0);
        expect(posted).toHaveLength(1);
    });
});
