// @vitest-environment node
// THE PROOF A NODE GIVES WITH ITS ANSWER REACHES THE ROW, CHECKED (signed-rows.ts: `packedProof`, `proofOf`, `rowOf`,
// `merged`, `provenOf`; carried to the fold by signed-log.ts). Held to the worked examples every reader is held to,
// doc/consensus/vectors/inclusion-proof.json: the proofs here are the file's, written as a node writes them in the
// JSON of its reply, and a proof's packed bytes are only ever the file's `packed` (how the bytes lie is the record's
// own business: inclusion-proof.ts).
//
// THE FILE'S RECORDS ARE READ AS THEY ARE: every header of it has a deployment root, as the header of every block
// has, and a case's `header`, `packed` and `blockId` are the file's own bytes.
//
// The file is read from the repository, not copied here: one that is missing fails this whole file.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex as hex, hexToBytes as unhex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { BlockHeaderRecord, InclusionProofRecord, checkInclusionProof, readHashedHeader } from "./inclusion-proof";
import { NOTED_PROOF, type Note, dropHeld, heldNotes, noteAnswered, noteSending, replyOf, setFold } from "./signed-log";
import { MOST_WITHDRAWN, PROOF_WORDS, type SignedRow, foldNoted, memorySigned, merged, packedProof, proofOf, provenOf, rowOf, stateOf } from "./signed-rows";
import { HOST_SIGNED_PENDING_PREFIX } from "./storage-keys";
import { packSignedTransaction, packTransaction } from "./transaction";
import { named } from "../test/named";

type Proves = {
    name: string;
    transactionId: string;
    blockId: string;
    packed: string;
    place: number;
    leaves: number;
    subjective: string[];
    siblings: string;
    proofHash: string;
    header: string;
    headerBlockNum: number;
    subjectiveHash: string;
};
type Refused = { name: string; transactionId: string; blockId: string; packed: string };

const folder = resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors");
const vectors = JSON.parse(readFileSync(resolve(folder, "inclusion-proof.json"), "utf8")) as { proves: Proves[]; refused: Refused[] };
/** The file's proving cases, each under its name (inclusion-proof.test.ts holds the file to the names it must have). */
const PROVES = vectors.proves.map((v) => [v.name, v] as const);
const ONLY = vectors.proves.find((v) => v.name === "the only transaction of its block")!;
const OTHER = vectors.proves.find((v) => v.name === "the second of two")!;

const up = (text: string) => text.toUpperCase();
/**
 * A proof's members AS A NODE WRITES THEM in the JSON of its reply (psio's I-JSON): the two numbers as numbers, bytes
 * as hex in CAPITALS, the list of byte strings as a list of such.
 */
const asNode = (v: Proves) => ({ place: v.place, leaves: v.leaves, subjective: v.subjective.map(up), siblings: up(v.siblings), proofHash: up(v.proofHash), header: up(v.header) });
/** The same with the hex as the file has it: in small letters. */
const asFile = (v: Proves) => ({ place: v.place, leaves: v.leaves, subjective: v.subjective, siblings: v.siblings, proofHash: v.proofHash, header: v.header });
const blockOfCase = (v: Proves) => ({ number: v.headerBlockNum, id: v.blockId });

const CHAIN = "c0ffee";
/** A signed transaction of `alice`: its packed transaction, its id, and what is sent. */
const signed = () => {
    const tx = packTransaction(named([{ sender: "alice", service: "tokens", method: "transfer", data: Uint8Array.of(1, 2, 3) }]), { expiration: 1_800_000_000n, flags: 0, refBlockIndex: 7, claimBudget: 0x2abc }, [
        { verifier: new Uint8Array(32).fill(0xc7), data: Uint8Array.of(9) },
    ]);
    return { tx, id: hex(sha256(tx)), bytes: packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]) };
};

/**
 * A BLOCK OF ONE TRANSACTION, `transactionId`, made from the file's first case: that case's header with the `trxHash`
 * this transaction gives, the block that header is of, and the proof as a node writes it. (A test below holds this to
 * the file: made for the file's own transaction it is the file's case.)
 */
const blockOf = (transactionId: string) => {
    const leaf = sha256(Uint8Array.of(0, ...unhex(transactionId), ...unhex(ONLY.subjectiveHash)));
    const trxHash = sha256(Uint8Array.of(...leaf, ...unhex(ONLY.proofHash)));
    const header = BlockHeaderRecord.encodeChecked({ ...BlockHeaderRecord.decode(unhex(ONLY.header)), trxHash });
    const hashed = readHashedHeader(header);
    if ("proven" in hashed) throw new Error(hashed.why);
    return { block: { number: hashed.blockNum, id: hashed.blockId }, proof: { ...asNode(ONLY), header: up(hex(header)) } };
};

/** The note of a push of `bytes` (`size`) that was answered with `reply`, as the seam writes it. */
const answered = (size: number, reply: Record<string, unknown>, status = 200): Note => ({ v: 1, at: 1000, to: "", size, path: "plugin", ...replyOf(status, JSON.stringify(reply), 1500) });
const inBlock = (id: string, block: { number: number; id: string }, proof: unknown, more: Record<string, unknown> = {}) => ({ level: "block", outcome: "ok", id, block, trace: null, error: null, refusal: null, proof, ...more });

/** What a row says of proofs: its four members. */
const said = (row: SignedRow) => ({ proof: row.proof, proofRefused: row.proofRefused, proofUnchecked: row.proofUnchecked, withdrawn: row.withdrawn });
const NOTHING = { proof: undefined, proofRefused: undefined, proofUnchecked: undefined, withdrawn: undefined };

/** This origin's localStorage for a test (the test environment has none): a map. */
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
beforeEach(() => {
    Object.defineProperty(globalThis, "localStorage", { value: storage(), configurable: true, writable: true });
    for (const [name] of heldNotes()) dropHeld(name);
    // (The fold is run by each test itself.)
    setFold(undefined);
});
afterEach(() => {
    if (before) Object.defineProperty(globalThis, "localStorage", before);
    else delete (globalThis as { localStorage?: unknown }).localStorage;
});

describe("the reply's `proof` member is the record of a proof", () => {
    it.each(PROVES)("as a node writes it, and with the hex in small letters, it packs to exactly the file's bytes: %s", (_name, v) => {
        expect(hex(packedProof(asNode(v)))).toBe(v.packed);
        expect(hex(packedProof(asFile(v)))).toBe(v.packed);
    });
    it.each(PROVES)("psio writes the file's bytes as JSON in that same form: %s", (_name, v) => {
        expect(JSON.parse(InclusionProofRecord.psszToJson(unhex(v.packed), "ijson"))).toEqual(asNode(v));
    });
    it("a member the record has not is passed over: what is packed is the record alone", () => {
        expect(hex(packedProof({ later: [1, { deep: null }], ...asNode(ONLY), more: "x" }))).toBe(ONLY.packed);
    });
});

describe("what the fold makes of the proof an answer carried", () => {
    it.each(PROVES)("checked against the transaction's id and the block the answer names, it is the row's proof, with the block it is of: %s", (_name, v) => {
        expect(proofOf({ proof: asNode(v) }, v.transactionId, { id: v.blockId }, 7000)).toEqual({ proof: { packed: unhex(v.packed), block: blockOfCase(v), at: 7000 } });
    });
    it("THE BLOCK IS THE ONE THE ANSWER NAMES: a proof that proves its transaction to be in another block is refused at `blockId`", () => {
        expect(proofOf({ proof: asNode(ONLY) }, ONLY.transactionId, { id: OTHER.blockId }, 7000)).toEqual({
            proofRefused: { step: "blockId", why: `the proof is of block ${ONLY.blockId}, not of block ${OTHER.blockId}`, at: 7000 },
        });
    });
    it("an answer that names no block: the proof is refused, and is never asked which block it is of", () => {
        expect(proofOf({ proof: asNode(ONLY) }, ONLY.transactionId, undefined, 7000)).toEqual({ proofRefused: { step: "blockId", why: "the node gave a proof and named no block for it to be of", at: 7000 } });
    });
    /** The file's refused cases that are a record in form, with the step the check refuses each at (inclusion-proof.test.ts). */
    const RECORDS = [
        ["one bit of the path changed", "trxHash"],
        ["another place", "trxHash"],
        ["what it was billed changed", "trxHash"],
        ["another number of leaves", "path"],
        ["another transaction's id", "trxHash"],
        ["another hash of the proofs", "trxHash"],
        ["one bit of the header changed", "blockId"],
        ["a byte too few in the path", "path"],
        ["the id of another block", "blockId"],
        ["a header that has authCode, an empty list", "header"],
        ["a byte after the record, which is one more byte of the header", "header"],
        ["cut one byte short", "header"],
        // (Every hash of this one holds, and the block it names is its header's as given: the header is not exactly its own packing.)
        ["of the case `header with new producers, one with a finality key`: in the header's record one claim has a fixed part of 40 where a claim's is 36, and the id is of the header's bytes as they are given", "header"],
    ];
    it("the file's refused records, as a node would write them: each is refused at the check's step, in the check's words", () => {
        const records = vectors.refused.filter((r) => InclusionProofRecord.validate(unhex(r.packed)).ok);
        const got = records.map((r) => ({ name: r.name, ...proofOf({ proof: JSON.parse(InclusionProofRecord.psszToJson(unhex(r.packed), "ijson")) }, r.transactionId, { id: r.blockId }, 7000) }));
        expect(got.map((one) => [one.name, one.proofRefused?.step])).toEqual(RECORDS);
        expect(got).toEqual(
            records.map((r) => {
                const direct = checkInclusionProof(unhex(r.packed), unhex(r.transactionId), r.blockId);
                return { name: r.name, proofRefused: { step: "step" in direct ? direct.step : "", why: "why" in direct ? direct.why : "", at: 7000 } };
            }),
        );
    });
    it("what is not the record of a proof is refused at `record`, with why", () => {
        const { header: _header, ...noHeader } = asNode(ONLY);
        const not: [string, unknown][] = [
            ["a word", "a proof"],
            ["a number", 7],
            ["a list", [1, 2]],
            ["no members", {}],
            ["no header", noHeader],
            ["a place past 32 bits", { ...asNode(ONLY), place: 2 ** 32 }],
            ["a place below 0", { ...asNode(ONLY), place: -1 }],
            ["a place that is no whole number", { ...asNode(ONLY), place: 0.5 }],
            ["hex of an odd number of digits", { ...asNode(ONLY), header: `${asNode(ONLY).header}0` }],
            ["what is not hex", { ...asNode(ONLY), siblings: "zz" }],
            ["a hash of 31 bytes", { ...asNode(ONLY), proofHash: asNode(ONLY).proofHash.slice(2) }],
            ["subjective data that is no list", { ...asNode(ONLY), subjective: "00" }],
        ];
        const got = not.map(([name, given]) => {
            const made = proofOf({ proof: given }, ONLY.transactionId, { id: ONLY.blockId }, 7000);
            return [name, Object.keys(made).join(), made.proofRefused?.step, made.proofRefused?.why.startsWith("what the node gave is not the record of a proof: "), made.proofRefused?.at];
        });
        expect(got).toEqual(not.map(([name]) => [name, "proofRefused", "record", true, 7000]));
    });
    it("no id to check against (the bytes could not be read, or were not kept): nothing is checked and nothing is said of the proof", () => {
        expect(proofOf({ proof: asNode(ONLY) }, "", { id: ONLY.blockId }, 7000)).toEqual({ proofUnchecked: { why: "the node gave a proof, and the bytes that were sent are not here to check it against", at: 7000 } });
    });
    it("a proof that was too long to be kept: nothing is checked, and the row says that one was given", () => {
        expect(proofOf({ proofOver: 20_000 }, ONLY.transactionId, { id: ONLY.blockId }, 7000)).toEqual({
            proofUnchecked: { why: `the node gave a proof of 20000 characters, more than the ${NOTED_PROOF} that are kept`, at: 7000 },
        });
        expect(proofOf({ proofOver: 0 }, ONLY.transactionId, { id: ONLY.blockId }, 7000)).toEqual({ proofUnchecked: { why: "the node gave a proof that could not be kept", at: 7000 } });
    });
    it("no proof carried: nothing", () => {
        expect([proofOf({}, ONLY.transactionId, { id: ONLY.blockId }, 7000), proofOf({ proof: null }, ONLY.transactionId, { id: ONLY.blockId }, 7000)]).toStrictEqual([{}, {}]);
    });
    it("the words kept for why are bounded, and nothing the check or the reading does can throw out of the fold", async () => {
        const long = "w".repeat(PROOF_WORDS + 300);
        const acts: { record(): Uint8Array; check(): unknown } = { record: () => unhex(ONLY.packed), check: () => ({ proven: false, step: "path", why: long }) };
        vi.doMock("./inclusion-proof", async (original) => ({
            ...(await original<typeof import("./inclusion-proof")>()),
            InclusionProofRecord: { jsonToPssz: () => acts.record() },
            checkInclusionProof: () => acts.check(),
        }));
        vi.resetModules();
        try {
            const rows = await import("./signed-rows");
            const make = () => rows.proofOf({ proof: asNode(ONLY) }, ONLY.transactionId, { id: ONLY.blockId }, 7000);
            expect(make()).toEqual({ proofRefused: { step: "path", why: long.slice(0, PROOF_WORDS), at: 7000 } });
            acts.check = () => {
                throw new Error(long);
            };
            expect(make()).toEqual({ proofUnchecked: { why: `the node's proof could not be checked: ${long}`.slice(0, PROOF_WORDS), at: 7000 } });
            acts.record = () => {
                throw new Error(long);
            };
            expect(make()).toEqual({ proofRefused: { step: "record", why: `what the node gave is not the record of a proof: ${long}`.slice(0, PROOF_WORDS), at: 7000 } });
        } finally {
            vi.doUnmock("./inclusion-proof");
            vi.resetModules();
        }
    });
});

describe("the row of a push that was answered with a proof", () => {
    it("the block made here for a test's own transaction is the file's case when it is made for the file's transaction", () => {
        expect(blockOf(ONLY.transactionId)).toEqual({ block: blockOfCase(ONLY), proof: asNode(ONLY) });
    });
    it("in a block, with the proof of it: the row holds the proof that checked and the block it is of, and the node's word holds none of it", () => {
        const { id, bytes } = signed();
        const mine = blockOf(id);
        const row = rowOf("n", answered(bytes.length, inBlock(id, mine.block, mine.proof)), bytes, 2000);
        expect(said(row)).toEqual({ ...NOTHING, proof: { packed: packedProof(mine.proof), block: mine.block, at: 2000 } });
        expect(row.answer).toEqual({ at: 1500, status: 200, level: "block", outcome: "ok", id, block: mine.block });
        // (What a database keeps of bytes is their whole buffer: the proof's are its own and no more.)
        expect(row.proof?.packed.buffer.byteLength).toBe(row.proof?.packed.length);
    });
    it("THE ID IS THE ID OF THE BYTES THAT WERE SENT, never the node's word for it: the node names another transaction and proves that one", () => {
        const { bytes } = signed();
        // (The file's transaction, with the file's block and the proof of it: it is not what was sent.)
        const row = rowOf("n", answered(bytes.length, inBlock(ONLY.transactionId, blockOfCase(ONLY), asNode(ONLY))), bytes, 2000);
        expect(said(row)).toEqual({ ...NOTHING, proofRefused: { step: "trxHash", why: "what the transaction and the path fold to is not under the header's trxHash", at: 2000 } });
    });
    it("and the node names another transaction in its word, and proves the one that was sent: that is proven", () => {
        const { id, bytes } = signed();
        const mine = blockOf(id);
        const row = rowOf("n", answered(bytes.length, inBlock(ONLY.transactionId, mine.block, mine.proof)), bytes, 2000);
        expect(said(row)).toEqual({ ...NOTHING, proof: { packed: packedProof(mine.proof), block: mine.block, at: 2000 } });
    });
    it("A PROOF IS OF A BLOCK ONLY WHERE THE REPLY NAMES THE BLOCK: at a level below `block`, or not ok, with no block named, it is refused", () => {
        const { id, bytes } = signed();
        const mine = blockOf(id);
        const noBlock = { ...NOTHING, proofRefused: { step: "blockId", why: "the node gave a proof and named no block for it to be of", at: 2000 } };
        const rows = [inBlock(id, mine.block, mine.proof, { level: "speculative", block: null }), inBlock(id, mine.block, mine.proof, { outcome: "failed", block: null })].map((reply) => said(rowOf("n", answered(bytes.length, reply), bytes, 2000)));
        expect(rows).toEqual([noBlock, noBlock]);
    });
    it("what is proven is kept apart from what the node says: a reply that names the block and proves it, and says no more than `speculative`", () => {
        const { id, bytes } = signed();
        const mine = blockOf(id);
        const row = rowOf("n", answered(bytes.length, inBlock(id, mine.block, mine.proof, { level: "speculative" })), bytes, 2000);
        expect([stateOf(row), provenOf(row)]).toEqual(["accepted", { is: "proven", block: mine.block, at: 2000 }]);
    });
    it("a row whose bytes are not here, or are no transaction, claims nothing: the proof is not checked, and the row says so", () => {
        const { id, bytes } = signed();
        const mine = blockOf(id);
        const note = answered(bytes.length, inBlock(id, mine.block, mine.proof));
        const unchecked = { ...NOTHING, proofUnchecked: { why: "the node gave a proof, and the bytes that were sent are not here to check it against", at: 2000 } };
        const rows = [rowOf("n", note, undefined, 2000), rowOf("n", note, Uint8Array.of(1, 2, 3), 2000)];
        expect(rows.map(said)).toEqual([unchecked, unchecked]);
        expect(rows.map(provenOf)).toEqual([undefined, undefined]);
    });
    it("a proof longer than a note keeps: the row says that one was given and that it was not checked", () => {
        const { id, bytes } = signed();
        const mine = blockOf(id);
        const long = { ...mine.proof, more: "0".repeat(NOTED_PROOF) };
        const row = rowOf("n", answered(bytes.length, inBlock(id, mine.block, long)), bytes, 2000);
        expect(said(row)).toEqual({ ...NOTHING, proofUnchecked: { why: `the node gave a proof of ${JSON.stringify(long).length} characters, more than the ${NOTED_PROOF} that are kept`, at: 2000 } });
    });
});

describe("notes with a proof become rows", () => {
    const fold = (now: number, store = memorySigned()) => ({ store, run: () => foldNoted({ chain: async () => CHAIN, store, now: () => now }) });

    it("a push and its answer with the proof: the row is proven, at the time of the fold", async () => {
        const { id, bytes } = signed();
        const mine = blockOf(id);
        const sent = noteSending(bytes, { path: "plugin", app: "wallet" }, undefined, 1000);
        noteAnswered(sent, 200, JSON.stringify(inBlock(id, mine.block, mine.proof)), 1500);
        const { store, run } = fold(2000);
        await run();
        const [row] = await store.list(CHAIN, "alice");
        expect(said(row)).toEqual({ ...NOTHING, proof: { packed: packedProof(mine.proof), block: mine.block, at: 2000 } });
        expect([stateOf(row), provenOf(row)]).toEqual(["in-block", { is: "proven", block: mine.block, at: 2000 }]);
    });
    it("an answer with its proof that comes after a first folding is written to the same row", async () => {
        const { id, bytes } = signed();
        const mine = blockOf(id);
        const sent = noteSending(bytes, { path: "plugin" }, undefined, 1000);
        const store = memorySigned();
        await fold(2000, store).run();
        noteAnswered(sent, 200, JSON.stringify(inBlock(id, mine.block, mine.proof)), 2500);
        await fold(3000, store).run();
        const rows = await store.list(CHAIN, "alice");
        expect(rows.map(said)).toEqual([{ ...NOTHING, proof: { packed: packedProof(mine.proof), block: mine.block, at: 3000 } }]);
    });
    it("A NOTE WITH NO PROOF BESIDE ITS ANSWER (as a node that gives none leaves it) folds to the row it always did: nothing of proofs is in it", async () => {
        const { id, bytes } = signed();
        const answer = { at: 1500, status: 200, level: "block", outcome: "ok", id, block: { number: 379, id: "cd".repeat(32) } };
        // (Another page's note, of this chain: one that names no chain is not folded, signed-log.test.ts.)
        localStorage.setItem(`${HOST_SIGNED_PENDING_PREFIX}old`, JSON.stringify({ v: 1, at: 1000, to: "https://transact.net.example", size: bytes.length, chain: CHAIN, path: "plugin", app: "wallet", bytes: btoa(String.fromCharCode(...bytes)), answer }));
        const { store, run } = fold(2000);
        await run();
        expect(await store.list(CHAIN, "alice")).toStrictEqual([
            {
                v: 1,
                name: "old",
                at: 1000,
                path: "plugin",
                app: "wallet",
                account: "alice",
                to: "https://transact.net.example",
                id,
                actions: [{ sender: "alice", service: "tokens", method: "transfer", size: 3 }],
                actionCount: 1,
                tapos: { expiration: 1_800_000_000, flags: 0, refBlockIndex: 7, claimBudget: 0x2abc },
                claims: 1,
                proofs: 1,
                size: bytes.length,
                bytes,
                answer,
            },
        ]);
    });
});

describe("a row written again: what two writings say of proofs", () => {
    const { bytes } = signed();
    const plain = rowOf("n", { v: 1, at: 1, to: "", size: bytes.length, path: "plugin" }, bytes);
    const row = (more: Partial<SignedRow>): SignedRow => ({ ...plain, ...more });
    const block = (n: number) => ({ number: n, id: n.toString(16).padStart(2, "0").repeat(32) });
    const proof = (n: number, at: number, final?: true) => ({ packed: unhex(ONLY.packed), block: block(n), at, ...(final ? { final } : {}) });
    const refused = (at: number, step = "trxHash") => ({ step, why: "it did not check", at });
    const unchecked = (at: number) => ({ why: "it was not checked", at });
    const gone = (n: number, at: number) => ({ ...block(n), at });

    it("A PROOF IS NEVER LOST to a later writing that has none, nor an earlier row's absence of one kept over a proof", () => {
        expect(said(merged(row({ proof: proof(1, 100) }), plain))).toEqual({ ...NOTHING, proof: proof(1, 100) });
        expect(said(merged(plain, row({ proof: proof(1, 100) })))).toEqual({ ...NOTHING, proof: proof(1, 100) });
    });
    it("of two proofs of THE SAME BLOCK the one checked first stays, in whichever order they are written, and nothing is withdrawn", () => {
        expect(said(merged(row({ proof: proof(1, 100) }), row({ proof: proof(1, 200) })))).toEqual({ ...NOTHING, proof: proof(1, 100) });
        expect(said(merged(row({ proof: proof(1, 200) }), row({ proof: proof(1, 100) })))).toEqual({ ...NOTHING, proof: proof(1, 100) });
    });
    it("and what either of the two says of that block being final is kept", () => {
        expect(merged(row({ proof: proof(1, 100) }), row({ proof: proof(1, 200, true) })).proof).toEqual(proof(1, 100, true));
        expect(merged(row({ proof: proof(1, 200, true) }), row({ proof: proof(1, 100) })).proof).toEqual(proof(1, 100, true));
    });
    it("of two proofs of DIFFERENT BLOCKS the one checked later is the proof and the other's block is withdrawn, in whichever order they are written", () => {
        const later = { ...NOTHING, proof: proof(2, 200), withdrawn: [gone(1, 100)] };
        expect(said(merged(row({ proof: proof(1, 100) }), row({ proof: proof(2, 200) })))).toEqual(later);
        expect(said(merged(row({ proof: proof(2, 200) }), row({ proof: proof(1, 100) })))).toEqual(later);
    });
    it("checked at the same time: the writing that comes second is the proof", () => {
        expect(said(merged(row({ proof: proof(1, 100) }), row({ proof: proof(2, 100) })))).toEqual({ ...NOTHING, proof: proof(2, 100), withdrawn: [gone(1, 100)] });
    });
    it("a block of a proof that was final is withdrawn as any other: what is withdrawn says the block and when its proof was checked, and no more", () => {
        expect(merged(row({ proof: proof(1, 100, true) }), row({ proof: proof(2, 200) })).withdrawn).toStrictEqual([gone(1, 100)]);
    });
    it("the withdrawn are the newest first, each once, and at most so many: the oldest go", () => {
        const many = Array.from({ length: MOST_WITHDRAWN }, (_, i) => gone(10 + i, 10 + i));
        const there = row({ proof: proof(1, 100), withdrawn: many });
        const got = merged(there, row({ proof: proof(2, 200), withdrawn: [many[3], many[5]] })).withdrawn;
        expect(got).toEqual([gone(1, 100), ...many.slice(1).reverse()]);
    });
    it("A PROOF THAT DID NOT CHECK NEVER TAKES THE PLACE OF A PROOF: one of a later time stays beside it, and what is proven is the proof", () => {
        const both = merged(row({ proof: proof(1, 100) }), row({ proofRefused: refused(200) }));
        expect(said(both)).toEqual({ ...NOTHING, proof: proof(1, 100), proofRefused: refused(200) });
        expect(provenOf(both)).toEqual({ is: "proven", block: block(1), at: 100 });
    });
    it("A PROOF CLEARS what did not check, or was not checked, AT AN EARLIER TIME, in whichever order they are written; of the same time, it stays", () => {
        const earlier = row({ proofRefused: refused(100), proofUnchecked: unchecked(100) });
        expect(said(merged(earlier, row({ proof: proof(1, 200) })))).toEqual({ ...NOTHING, proof: proof(1, 200) });
        expect(said(merged(row({ proof: proof(1, 200) }), earlier))).toEqual({ ...NOTHING, proof: proof(1, 200) });
        const same = row({ proofRefused: refused(200), proofUnchecked: unchecked(200) });
        expect(said(merged(same, row({ proof: proof(1, 200) })))).toEqual({ ...NOTHING, proof: proof(1, 200), proofRefused: refused(200), proofUnchecked: unchecked(200) });
        // (Two proofs of one block: the proof keeps the first check's time, and the later check still clears what came between the two.)
        expect(said(merged(row({ proof: proof(1, 100) }), row({ proof: proof(1, 300), proofRefused: refused(200) })))).toEqual({ ...NOTHING, proof: proof(1, 100) });
    });
    it("of two that did not check, and of two that were not checked, the later stays, in whichever order they are written; of the same time, the second", () => {
        const [first, second] = [row({ proofRefused: refused(100, "path"), proofUnchecked: unchecked(100) }), row({ proofRefused: refused(200, "record"), proofUnchecked: unchecked(200) })];
        const later = { ...NOTHING, proofRefused: refused(200, "record"), proofUnchecked: unchecked(200) };
        expect(said(merged(first, second))).toEqual(later);
        expect(said(merged(second, first))).toEqual(later);
        // (Of the same time: the writing that comes second.)
        expect(merged(row({ proofRefused: refused(100, "path") }), row({ proofRefused: refused(100, "record") })).proofRefused).toEqual(refused(100, "record"));
    });
    it("a later writing that could not read the bytes: what was read stays, and so does the proof, with the later writing's word that it checked nothing", () => {
        const { bytes: _bytes, ...unreadable } = row({ id: "", actions: [], actionCount: 0, unread: "the bytes were not kept", proofUnchecked: unchecked(200) });
        const both = merged(row({ proof: proof(1, 100) }), unreadable);
        expect([both.id, said(both)]).toEqual([plain.id, { ...NOTHING, proof: proof(1, 100), proofUnchecked: unchecked(200) }]);
    });
    it("the store writes a row with what is there: a proof of another block, written to the same row, withdraws the first", async () => {
        const store = memorySigned();
        await store.put(CHAIN, row({ proof: proof(1, 100) }));
        await store.put(CHAIN, row({ proof: proof(2, 200) }));
        expect((await store.list(CHAIN, "alice")).map(said)).toEqual([{ ...NOTHING, proof: proof(2, 200), withdrawn: [gone(1, 100)] }]);
    });
});

describe("what is proven to the sender, for a reader of a row", () => {
    const block = { number: 379, id: "cd".repeat(32) };
    const proof = { packed: unhex(ONLY.packed), block, at: 100 };
    const refused = { step: "trxHash", why: "it did not check", at: 200 };

    it("proven, with the block and when: the block's id and number and nothing else of the proof", () => {
        expect(provenOf({ proof })).toStrictEqual({ is: "proven", block, at: 100 });
    });
    it("proven, of a block the node called final: that word is with it", () => {
        expect(provenOf({ proof: { ...proof, final: true } })).toStrictEqual({ is: "proven", block, at: 100, final: true });
    });
    it("refused, with the step and why, where no proof has checked; and a proof that checked stays what is proven beside a later refusal", () => {
        expect(provenOf({ proofRefused: refused })).toStrictEqual({ is: "refused", step: "trxHash", why: "it did not check", at: 200 });
        expect(provenOf({ proof, proofRefused: refused })).toStrictEqual({ is: "proven", block, at: 100 });
    });
    it("nothing: no proof was given, or none was checked", () => {
        const row: Pick<SignedRow, "proof" | "proofRefused" | "proofUnchecked"> = { proofUnchecked: { why: "it was not checked", at: 300 } };
        expect([provenOf({}), provenOf(row)]).toEqual([undefined, undefined]);
    });
});
