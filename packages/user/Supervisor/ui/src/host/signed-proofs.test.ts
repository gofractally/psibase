// @vitest-environment node
// THE SENDER ASKS A NODE FOR THE PROOF (signed-proofs.ts): the request's and the answer's records, what is sent for a
// row, and what an answer makes of a row; and what the rows' own rule (signed-rows.ts `merged`) makes of a proof that
// was withdrawn.
//
// THE RECORDS ARE HELD TO THE NODE SIDE'S WORKED EXAMPLES, packages/system/Transact/test/tx-proof-vectors.json: every
// request there is what this packs, byte for byte, and every answer there is read and packed again the same. No bytes
// of a request or of an answer are written in this file. The proofs are those of
// doc/consensus/vectors/inclusion-proof.json, and of blocks made from its first case for the transaction of a row.
//
// Both files are read from the repository, not copied here: one that is missing fails this whole file.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex as hex, hexToBytes as unhex } from "@noble/hashes/utils";
import { describe, expect, it } from "vitest";

import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { BlockHeaderRecord, readHashedHeader } from "./inclusion-proof";
import { type Note, replyOf } from "./signed-log";
import { type ProofAnswer, type ProofRequest, afterAnswer, packAnswer, packRequest, readAnswer, readRequest, requestFor } from "./signed-proofs";
import { type SignedRow, memorySigned, merged, packedProof, rowOf } from "./signed-rows";
import { packSignedTransaction, packTransaction } from "./transaction";

type Proves = { name: string; transactionId: string; blockId: string; packed: string; place: number; leaves: number; subjective: string[]; siblings: string; proofHash: string; header: string; headerBlockNum: number; subjectiveHash: string };
const proofs = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/inclusion-proof.json"), "utf8")) as { proves: Proves[] };
const ONLY = proofs.proves.find((v) => v.name === "the only transaction of its block")!;

type AskedCase = { name: string; id: string; block: number | null; have: string | null; packed: string };
type OtherBody = { name: string; bytes: string };
type AnsweredCase = { name: string; outcome: string; block: { number: number; id: string } | null; final: boolean | null; proof: string | null; proofOf?: string; transactionId?: string; packed: string };
const asking = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../system/Transact/test/tx-proof-vectors.json"), "utf8")) as {
    requests: AskedCase[];
    requestsRefused: OtherBody[];
    requestsTakenAs: (OtherBody & { id: string; block: number | null; have: string | null })[];
    answers: AnsweredCase[];
};
/** A case of the file as this file's functions take it: a member that is not there is not a member. */
const requestOf = (c: { id: string; block: number | null; have: string | null }): ProofRequest => ({ id: c.id, ...(c.block !== null ? { block: c.block } : {}), ...(c.have !== null ? { have: c.have } : {}) });
const answerOf = (c: AnsweredCase): ProofAnswer => ({ outcome: c.outcome, ...(c.block ? { block: c.block } : {}), ...(c.final !== null ? { final: c.final } : {}), ...(c.proof !== null ? { proof: unhex(c.proof) } : {}) });
/** An answer with its proof as hex: what two answers are compared by. */
const shown = (a: ProofAnswer | undefined) => a && { ...a, ...(a.proof ? { proof: hex(a.proof) } : {}) };

const up = (text: string) => text.toUpperCase();
const CHAIN = "c0ffee";
const TAPOS = { expiration: 1_800_000_000n, refBlockSuffix: 0xdeadbeef, flags: 0, refBlockIndex: 7 };
/** A signed transaction with one action for each sender named: its id, and what is sent. */
const signedBy = (...senders: string[]) => {
    const tx = packTransaction(
        senders.map((sender) => ({ sender, service: "tokens", method: "transfer", data: Uint8Array.of(1, 2, 3) })),
        TAPOS,
        [],
    );
    return { id: hex(sha256(tx)), bytes: packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]) };
};
const MINE = signedBy("alice");

/**
 * A BLOCK OF ONE TRANSACTION, `transactionId`, made from the proofs' first case: that case's header with the
 * `trxHash` this transaction gives, and `change` (another time: another block at the same height; another number:
 * another height). The block that header is of, the proof as a node writes it, and the proof's record packed.
 */
const blockOf = (transactionId: string, change: { time?: number; blockNum?: number } = {}) => {
    const leaf = sha256(Uint8Array.of(0, ...unhex(transactionId), ...unhex(ONLY.subjectiveHash)));
    const trxHash = sha256(Uint8Array.of(...leaf, ...unhex(ONLY.proofHash)));
    const header = BlockHeaderRecord.encodeChecked({ ...BlockHeaderRecord.decode(unhex(ONLY.header)), trxHash, ...change });
    const hashed = readHashedHeader(header);
    if ("proven" in hashed) throw new Error(hashed.why);
    const proof = { place: ONLY.place, leaves: ONLY.leaves, subjective: ONLY.subjective.map(up), siblings: up(ONLY.siblings), proofHash: up(ONLY.proofHash), header: up(hex(header)) };
    return { block: { number: hashed.blockNum, id: hashed.blockId }, proof, packed: packedProof(proof) };
};
/** The block the transaction is in, another block at the same height (the chain switched forks), and one a height on. */
const A = blockOf(MINE.id);
const B = blockOf(MINE.id, { time: 1_700_000_123 });
const HIGHER = blockOf(MINE.id, { blockNum: A.block.number + 1 });
/** A block that holds ANOTHER transaction, and not this one. */
const NOT_MINE = blockOf(signedBy("bob").id);

/** The note of a push of `sent` that was answered with `reply`, as the seam writes it; with none: never answered. */
const noteOf = (sent: { bytes: Uint8Array }, reply?: Record<string, unknown>, status = 200, person?: string): Note => ({
    v: 1,
    at: 1000,
    to: "",
    size: sent.bytes.length,
    path: "plugin",
    ...(person ? { person } : {}),
    ...(reply ? replyOf(status, JSON.stringify(reply), 1500) : {}),
});
const inBlock = (id: string, block: { number: number; id: string }, proof: unknown) => ({ level: "block", outcome: "ok", id, block, trace: null, error: null, refusal: null, proof });
/** The row of the transaction, as the fold makes it at 2000. */
const rowWith = (reply?: Record<string, unknown>, status = 200) => rowOf("aa11bb22", noteOf(MINE, reply, status), MINE.bytes, 2000);
/** Never answered: "sent". */
const sentRow = () => rowWith();
/** The node said which block, and gave no proof. */
const saidRow = () => rowWith(inBlock(MINE.id, A.block, null));
/** The node's proof of block A checked, at 2000. */
const provenRow = () => rowWith(inBlock(MINE.id, A.block, A.proof));
const finalRow = (): SignedRow => {
    const row = provenRow();
    return { ...row, proof: { ...row.proof!, final: true } };
};

/** An answer as the node packs it. */
const answer = (outcome: string, more: Omit<ProofAnswer, "outcome"> = {}) => packAnswer({ outcome, ...more });
/** What a row says of proofs. */
const said = (row: SignedRow | undefined) => row && { proof: row.proof, proofRefused: row.proofRefused, proofUnchecked: row.proofUnchecked, withdrawn: row.withdrawn, unplaced: row.unplaced };
const NOW = 9000;

describe("the request's and the answer's records, held to the node side's worked examples", () => {
    it("the file has the cases this is held to", () => {
        expect(asking.requests.map((c) => c.name)).toEqual([
            "the id alone",
            "the id and the block to look in",
            "the id, the block and the id of the block the asker's proof is of",
            "the id and the id of the block the asker's proof is of",
            "block 0",
            "the highest block number",
        ]);
        expect(asking.answers.map((c) => c.name)).toEqual([
            "proof, of a block that is not yet final",
            "proof, of a final block",
            "unchanged, the block not yet final",
            "unchanged, the block final",
            "no_proof, the asker named no block",
            "no_proof, in the block the asker named",
            "over_limit, of the block named or recorded",
            "unknown",
            "not_held",
        ]);
        expect(asking.requestsRefused).toHaveLength(22);
        expect(asking.requestsTakenAs).toHaveLength(2);
    });
    it.each(asking.requests.map((c) => [c.name, c] as const))("a request is packed to exactly the file's bytes, and they read back as it: %s", (_name, c) => {
        expect(hex(packRequest(requestOf(c)))).toBe(c.packed);
        expect(readRequest(unhex(c.packed))).toStrictEqual(requestOf(c));
    });
    it.each(asking.answers.map((c) => [c.name, c] as const))("the file's bytes of an answer are read as its members, and those are packed to the same bytes: %s", (_name, c) => {
        expect(shown(readAnswer(unhex(c.packed)))).toStrictEqual(shown(answerOf(c)));
        expect(hex(packAnswer(answerOf(c)))).toBe(c.packed);
    });
    it("the proof in an answer of the file is the proofs' file's record of that name, for that transaction", () => {
        const withProof = asking.answers.filter((c) => c.proof !== null);
        expect(withProof).toHaveLength(2);
        for (const c of withProof) {
            const of = proofs.proves.find((v) => v.name === c.proofOf);
            expect({ proof: c.proof, transactionId: c.transactionId, block: c.block?.id }).toStrictEqual({ proof: of?.packed, transactionId: of?.transactionId, block: of?.blockId });
        }
    });
    it.each(asking.requestsRefused.map((c) => [c.name, c] as const))("a body the node refuses is not read as a request: %s", (_name, c) => {
        expect(readRequest(unhex(c.bytes))).toBeUndefined();
    });
    it.each(asking.requestsTakenAs.map((c) => [c.name, c] as const))("a request that has grown is read as the request it holds: %s", (_name, c) => {
        expect(readRequest(unhex(c.bytes))).toStrictEqual(requestOf(c));
    });
    // (An answer cut short inside its PROOF is still an answer: the proof's last member runs to the end, and the check refuses it.)
    it.each([
        ["no bytes", new Uint8Array(0)],
        ["three bytes", Uint8Array.of(1, 2, 3)],
        ["an answer cut short inside the block it names", answer("no_proof", { block: B.block }).subarray(0, -1)],
        ["the first seven bytes of an answer", answer("no_proof", { block: B.block }).subarray(0, 7)],
        ["a text", "proof"],
        ["nothing", undefined],
        ["why there is no answer", { failed: "request" }],
    ] as const)("what is not the bytes of an answer is nothing, and nothing is thrown: %s", (_name, not) => {
        expect(readAnswer(not)).toBeUndefined();
    });
    it.each([
        ["a text", "x"],
        ["nothing", undefined],
        ["a request that was not packed", { id: MINE.id }],
    ] as const)("what is not bytes is no request, and nothing is thrown: %s", (_name, not) => {
        expect(readRequest(not)).toBeUndefined();
    });
});

describe("what is sent for a row", () => {
    it("a row with a proof: the id, the proof's block and `have`, that block's id", () => {
        expect(requestFor(provenRow())).toStrictEqual({ id: MINE.id, block: A.block.number, have: A.block.id });
    });
    it("a row with only the node's word for a block: the id and that block's number", () => {
        expect(requestFor(saidRow())).toStrictEqual({ id: MINE.id, block: A.block.number });
    });
    it.each([
        ["never answered", () => sentRow()],
        ["accepted, and no block named", () => rowWith({ level: "speculative", outcome: "ok", id: MINE.id })],
        ["the node stopped waiting", () => rowWith({ outcome: "wait_ended" }, 503)],
    ] as const)("a row with neither a proof nor a block: the id alone: %s", (_name, row) => {
        expect(requestFor(row())).toStrictEqual({ id: MINE.id });
    });
    it("the block of the proof is what is named, where the node's word was for another", () => {
        const row = { ...provenRow(), answer: { ...provenRow().answer!, block: HIGHER.block } };
        expect(requestFor(row)).toStrictEqual({ id: MINE.id, block: A.block.number, have: A.block.id });
    });
    it("no id, nothing (a row as the store may hold one: its actions read, its id not)", () => {
        expect(requestFor({ ...sentRow(), id: "" })).toBeUndefined();
    });
    it("a row whose proof the node called final is not asked about again", () => {
        expect(requestFor(finalRow())).toBeUndefined();
    });
    it.each([
        ["a failed trial", () => rowWith({ level: "speculative", outcome: "trial_failed", id: MINE.id, error: "no" })],
        ["a refusal", () => rowWith({ cause: "service", text: "no" }, 500)],
        ["an expiry", () => rowWith({ level: "block", outcome: "expired", id: MINE.id })],
    ] as const)("a row the node refused outright is not asked about: %s", (_name, row) => {
        expect(requestFor(row())).toBeUndefined();
    });
    it("only for a sender: a row filed under an account that none of its actions was sent as is not asked about", () => {
        // (A page said whose it is, `person`; the actions were sent as two other accounts.)
        const others = signedBy("carol", "dave");
        expect(requestFor(rowOf("aa11bb22", noteOf(others, undefined, 200, "alice"), others.bytes, 2000))).toBeUndefined();
    });
    it("one of several senders is a sender", () => {
        const among = signedBy("carol", "alice");
        expect(requestFor(rowOf("aa11bb22", noteOf(among, undefined, 200, "alice"), among.bytes, 2000))).toStrictEqual({ id: among.id });
    });
    it("a row filed under nobody is nobody's to ask about, whatever its actions say", () => {
        expect(requestFor({ ...sentRow(), account: "", actions: [{ sender: "", service: "tokens", method: "transfer", size: 3 }] })).toBeUndefined();
    });
    it("a sender whose name is too long for its number is the sender its bytes name", () => {
        const LONG = "a-very-long-account-name";
        const long = signedBy(LONG);
        const row = rowOf("aa11bb22", noteOf(long, undefined, 200, LONG), long.bytes, 2000);
        expect([row.account, row.actions[0].sender]).toStrictEqual([LONG, accountName(accountNumber(LONG))]);
        expect(requestFor(row)).toStrictEqual({ id: long.id });
    });
});

describe("what an answer makes of a row", () => {
    it.each(asking.answers.filter((c) => c.proof !== null).map((c) => [c.name, c] as const))("the file's bytes of an answer give the row of that transaction its proof: %s", (_name, c) => {
        // (A row as the store may hold it: the transaction of the file was sent by nobody here.)
        const row: SignedRow = { ...sentRow(), id: c.transactionId! };
        const proof = afterAnswer(row, unhex(c.packed), NOW)?.proof;
        expect({ ...proof, packed: proof && hex(proof.packed) }).toStrictEqual({ packed: c.proof, block: c.block, at: NOW, ...(c.final ? { final: true } : {}) });
    });
    it("`proof`, and it holds: it is the row's proof, of the block the check found, checked now; nothing else of the row changes", () => {
        const row = sentRow();
        const next = afterAnswer(row, answer("proof", { block: A.block, final: false, proof: A.packed }), NOW);
        expect(said(next)).toStrictEqual({ proof: { packed: A.packed, block: A.block, at: NOW }, proofRefused: undefined, proofUnchecked: undefined, withdrawn: undefined, unplaced: undefined });
        const { proof: _proof, ...rest } = next!;
        expect(rest).toStrictEqual(row);
    });
    it("`proof` with `final`: the proof says the node called its block final", () => {
        expect(afterAnswer(sentRow(), answer("proof", { block: A.block, final: true, proof: A.packed }), NOW)?.proof).toStrictEqual({ packed: A.packed, block: A.block, at: NOW, final: true });
    });
    it("`proof` with `final`, of the block the row's proof is of: that proof stays as it was checked, and is final", () => {
        expect(afterAnswer(provenRow(), answer("proof", { block: A.block, final: true, proof: A.packed }), NOW)?.proof).toStrictEqual({ packed: A.packed, block: A.block, at: 2000, final: true });
    });
    it("`proof` of the block the row's proof is of, not final: nothing changes", () => {
        expect(afterAnswer(provenRow(), answer("proof", { block: A.block, final: false, proof: A.packed }), NOW)).toBeUndefined();
    });
    it("`proof` of another block: it is the row's proof, and the block of the one it had is withdrawn", () => {
        const next = afterAnswer(provenRow(), answer("proof", { block: B.block, final: false, proof: B.packed }), NOW);
        expect(said(next)).toStrictEqual({ proof: { packed: B.packed, block: B.block, at: NOW }, proofRefused: undefined, proofUnchecked: undefined, withdrawn: [{ ...A.block, at: 2000 }], unplaced: undefined });
    });
    it("`proof` of a block that holds another transaction: refused, with the step and when, and the proof the row had stays as it was", () => {
        const other = afterAnswer(provenRow(), answer("proof", { block: NOT_MINE.block, final: true, proof: NOT_MINE.packed }), NOW);
        expect({ refused: other?.proofRefused, proof: other?.proof }).toMatchObject({ refused: { step: "trxHash", at: NOW }, proof: provenRow().proof });
    });
    it("`proof` that holds, of another block than the one the answer names: refused, and the row has no proof", () => {
        const named = afterAnswer(sentRow(), answer("proof", { block: B.block, final: true, proof: A.packed }), NOW);
        expect(said(named)).toStrictEqual({ proof: undefined, proofRefused: { step: "blockId", why: expect.stringContaining(A.block.id) as string, at: NOW }, proofUnchecked: undefined, withdrawn: undefined, unplaced: undefined });
    });
    it("`proof` in an answer that lost its last byte on the way (the proof's header is a byte short): refused", () => {
        const whole = answer("proof", { block: A.block, final: true, proof: A.packed });
        expect(said(afterAnswer(sentRow(), whole.subarray(0, whole.length - 1), NOW))).toMatchObject({ proof: undefined, proofRefused: { step: "header", at: NOW } });
    });
    it("`proof` that names no block is not taken, though the proof would hold", () => {
        expect(afterAnswer(sentRow(), answer("proof", { final: true, proof: A.packed }), NOW)).toBeUndefined();
    });
    it("`unchanged`, of the block the row's proof is of, and final: the proof is final, and nothing else of the row changes", () => {
        const row = provenRow();
        expect(afterAnswer(row, answer("unchanged", { block: A.block, final: true }), NOW)).toStrictEqual({ ...row, proof: { ...row.proof!, final: true } });
    });
    it("`unchanged`, and not final: nothing changes", () => {
        expect(afterAnswer(provenRow(), answer("unchanged", { block: A.block, final: false }), NOW)).toBeUndefined();
    });
    it.each([
        ["another block's", { block: B.block, final: true }],
        ["no block named", { final: true }],
    ] as const)("`unchanged` is taken only for the block whose id was sent: %s changes nothing", (_name, more) => {
        expect(afterAnswer(provenRow(), answer("unchanged", more), NOW)).toBeUndefined();
    });
    it("`no_proof` naming another block at the height of the row's proof: the proof is withdrawn, and where the transaction is now is not known", () => {
        const next = afterAnswer(provenRow(), answer("no_proof", { block: B.block }), NOW);
        expect(said(next)).toStrictEqual({ proof: undefined, proofRefused: undefined, proofUnchecked: undefined, withdrawn: [{ ...A.block, at: 2000 }], unplaced: { was: A.block.id, named: B.block, at: NOW } });
    });
    it.each([
        ["the same block", () => provenRow(), A.block],
        ["a block at another height", () => provenRow(), HIGHER.block],
        ["a row that has only the node's word for its block", () => saidRow(), B.block],
    ] as const)("`no_proof` otherwise changes nothing: %s", (_name, row, block) => {
        expect(afterAnswer(row(), answer("no_proof", { block }), NOW)).toBeUndefined();
    });
    it.each(["unknown", "not_held", "over_limit", "a word nobody knows", ""])("`%s` changes nothing, whatever it names", (outcome) => {
        expect(afterAnswer(provenRow(), answer(outcome, { block: B.block, final: true, proof: B.packed }), NOW)).toBeUndefined();
    });
    it.each([
        ["a refused session", { failed: "session" }],
        ["a failed request", { failed: "request", why: "offline" }],
        ["nothing", undefined],
        ["bytes that are no record", Uint8Array.of(1, 2, 3)],
        ["an answer cut short inside the block it names", answer("no_proof", { block: B.block }).subarray(0, -1)],
        ["a request's bytes", packRequest({ id: MINE.id })],
    ] as const)("no answer changes nothing: %s", (_name, got) => {
        expect(afterAnswer(provenRow(), got, NOW)).toBeUndefined();
    });
    it("a row that is not asked about is not changed by an answer", () => {
        expect(afterAnswer(finalRow(), answer("proof", { block: B.block, final: false, proof: B.packed }), NOW)).toBeUndefined();
    });
});

describe("a withdrawn proof in the rows", () => {
    const withdrawnRow = () => afterAnswer(provenRow(), answer("no_proof", { block: B.block }), NOW)!;
    it("the store writes it over the row that had the proof: no proof, its block withdrawn", async () => {
        const store = memorySigned();
        await store.put(CHAIN, provenRow());
        await store.put(CHAIN, withdrawnRow());
        expect(said((await store.list(CHAIN, "alice"))[0])).toStrictEqual({ proof: undefined, proofRefused: undefined, proofUnchecked: undefined, withdrawn: [{ ...A.block, at: 2000 }], unplaced: { was: A.block.id, named: B.block, at: NOW } });
    });
    it("a later writing that still has that proof, as it was checked before, does not bring it back", () => {
        expect(said(merged(withdrawnRow(), provenRow()))).toStrictEqual(said(withdrawnRow()));
    });
    it("that block proven again AFTERWARDS is the row's proof, and nothing is unknown", () => {
        const again = afterAnswer(withdrawnRow(), answer("proof", { block: A.block, final: false, proof: A.packed }), NOW + 1);
        expect(said(again)).toStrictEqual({ proof: { packed: A.packed, block: A.block, at: NOW + 1 }, proofRefused: undefined, proofUnchecked: undefined, withdrawn: [{ ...A.block, at: 2000 }], unplaced: undefined });
    });
    it("a proof of another block is the row's proof, and nothing is unknown", () => {
        const moved = afterAnswer(withdrawnRow(), answer("proof", { block: B.block, final: false, proof: B.packed }), NOW + 1);
        expect(said(moved)).toStrictEqual({ proof: { packed: B.packed, block: B.block, at: NOW + 1 }, proofRefused: undefined, proofUnchecked: undefined, withdrawn: [{ ...A.block, at: 2000 }], unplaced: undefined });
    });
    it("a proof of a block the node called final is not withdrawn, and is not listed as one that went", () => {
        expect(said(merged(finalRow(), withdrawnRow()))).toStrictEqual(said(finalRow()));
    });
    it("it withdraws the proof of the block it names, and no other", () => {
        const other: SignedRow = { ...provenRow(), unplaced: { was: B.block.id, named: A.block, at: NOW } };
        expect(said(merged(provenRow(), other))).toStrictEqual(said(provenRow()));
    });
    it("of two, the later stays", () => {
        const first = withdrawnRow();
        const later: SignedRow = { ...first, unplaced: { was: A.block.id, named: HIGHER.block, at: NOW + 5 } };
        expect(merged(later, first).unplaced).toStrictEqual(later.unplaced);
    });
});
