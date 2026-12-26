// @vitest-environment node
// THE SENDER ASKS A NODE FOR THE PROOF (signed-proofs.ts): the request's and the answer's records, what is sent for a
// row, and what an answer makes of a row; what the rows' own rule (signed-rows.ts `merged`) makes of a proof that
// was withdrawn; and which rows a pass asks about, and what starts one, with a transport that writes down what it is
// asked and answers as the test says.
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
import { afterEach, describe, expect, it, vi } from "vitest";

import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import type { SocketLike } from "./events";
import { ClientHost, type HostDeps } from "./host";
import { BlockHeaderRecord, readHashedHeader } from "./inclusion-proof";
import { rooted } from "./inclusion-proof-rooted";
import { type Note, noteAnswered, noteSending, replyOf } from "./signed-log";
import {
    type AskDeps,
    type AskFailure,
    type ProofAnswer,
    type ProofRequest,
    afterAnswer,
    answeredRow,
    askProofs,
    askSoon,
    dueRows,
    foldThenAsk,
    forkNoticed,
    packAnswer,
    packRequest,
    readAnswer,
    readRequest,
    requestFor,
    setProofsPage,
    waitAfter,
} from "./signed-proofs";
import { type SignedRow, type SignedStore, browserSigned, memorySigned, merged, packedProof, proofOf, rowOf } from "./signed-rows";
import { memorySubscribed } from "./subscribed";
import { packSignedTransaction, packTransaction } from "./transaction";

type Proves = { name: string; transactionId: string; blockId: string; packed: string; place: number; leaves: number; subjective: string[]; siblings: string; proofHash: string; header: string; headerBlockNum: number; subjectiveHash: string };
/** The proofs' file AS IT IS: its headers have no deployment root, and neither have those of the proofs the answers' file carries. */
const filedProofs = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/inclusion-proof.json"), "utf8")) as { proves: Proves[] };
/**
 * Its cases WITH A ROOT GIVEN TO EACH HEADER HERE (./inclusion-proof-rooted.ts): the reader refuses a header without
 * one, so the blocks this file makes for a row's transaction are made from the first case's header with the root.
 * When the file's own headers carry roots, `rooted` changes nothing.
 */
const proofs = rooted(filedProofs);
const ONLY = proofs.proves.find((v) => v.name === "the only transaction of its block")!;

type AskedCase = { name: string; id: string; block: number | null; have: string | null; packed: string };
type OtherBody = { name: string; bytes: string };
type AnsweredCase = {
    name: string;
    outcome: string;
    block: { number: number; id: string } | null;
    final: boolean | null;
    proof: string | null;
    proofOf?: string;
    transactionId?: string;
    packed: string;
    /** The answer as the node writes it in JSON: every hash in upper case. */
    json: { block: { number: number; id: string } | null; proof: unknown };
};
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
/**
 * A case of the answers' file that carries a proof, WITH A ROOT IN THE HEADER OF ITS PROOF. The proof is the proofs'
 * file's record of that name (a test below holds the two files to each other as they are), so with the root it is
 * that record as `rooted` gives it, of the block with that record's new id; `packed` is then this file's own packing
 * of the answer, and the JSON the node would write has the new header and id in upper case. AS THE FILE HAS THEM the
 * reader refuses these proofs for the root their headers have not (a test below holds that, and turns over when the
 * file's proofs are of headers with roots).
 */
const withRoot = (c: AnsweredCase): AnsweredCase => {
    const of = proofs.proves.find((v) => v.name === c.proofOf)!;
    const block = { number: c.block!.number, id: of.blockId };
    const moved = { ...c, proof: of.packed, block, json: { block: { number: block.number, id: up(block.id) }, proof: { ...(c.json.proof as Record<string, unknown>), header: up(of.header) } } };
    return { ...moved, packed: hex(packAnswer(answerOf(moved))) };
};
const NO_ROOT = "the proof's header has no deploymentRoot, which the header of every block has";
const CHAIN = "c0ffee";
const TAPOS = { expiration: 1_800_000_000n, flags: 0, refBlockIndex: 7, claimBudget: 0x2000 };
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
        // (Both files as they are: the answers' file carries the proofs' file's records, whose headers have no root.)
        const withProof = asking.answers.filter((c) => c.proof !== null);
        expect(withProof).toHaveLength(2);
        for (const c of withProof) {
            const of = filedProofs.proves.find((v) => v.name === c.proofOf);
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
    it.each(asking.answers.filter((c) => c.proof !== null).map((c) => [c.name, c] as const))("an answer of the file, the header of its proof given a root, gives the row of that transaction its proof: %s", (_name, filed) => {
        const c = withRoot(filed);
        // (A row as the store may hold it: the transaction of the file was sent by nobody here.)
        const row: SignedRow = { ...sentRow(), id: c.transactionId! };
        const proof = afterAnswer(row, unhex(c.packed), NOW)?.proof;
        expect({ ...proof, packed: proof && hex(proof.packed) }).toStrictEqual({ packed: c.proof, block: c.block, at: NOW, ...(c.final ? { final: true } : {}) });
    });
    it.each(asking.answers.filter((c) => c.proof !== null).map((c) => [c.name, c] as const))("AS THE FILE HAS IT, the answer's proof is refused for the root its header has not, and the row gets no proof: %s", (_name, c) => {
        // (THIS TEST TURNS OVER when the file's proofs are of headers with roots: the file's own bytes then give the row its proof.)
        const row: SignedRow = { ...sentRow(), id: c.transactionId! };
        expect(said(afterAnswer(row, unhex(c.packed), NOW))).toStrictEqual({ proof: undefined, proofRefused: { step: "header", why: NO_ROOT, at: NOW }, proofUnchecked: undefined, withdrawn: undefined, unplaced: undefined });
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
    it.each(["no_proof", "over_limit"])("`%s` naming another block at the height of the row's proof: the proof is withdrawn, and where the transaction is now is not known", (outcome) => {
        const next = afterAnswer(provenRow(), answer(outcome, { block: B.block }), NOW);
        expect(said(next)).toStrictEqual({ proof: undefined, proofRefused: undefined, proofUnchecked: undefined, withdrawn: [{ ...A.block, at: 2000 }], unplaced: { was: A.block.id, named: B.block, at: NOW } });
    });
    describe.each(["no_proof", "over_limit"])("`%s` otherwise changes nothing", (outcome) => {
        it.each([
            ["the same block", () => provenRow(), A.block],
            ["a block at another height", () => provenRow(), HIGHER.block],
            ["a row that has only the node's word for its block", () => saidRow(), B.block],
        ] as const)("%s", (_name, row, block) => {
            expect(afterAnswer(row(), answer(outcome, { block }), NOW)).toBeUndefined();
        });
    });
    it.each(["unknown", "not_held", "a word nobody knows", ""])("`%s` changes nothing, whatever it names", (outcome) => {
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

describe("a push's reply that writes a hash in upper case (as the node's JSON writes the block of an answer about a proof)", () => {
    // (`PushReply` declares its ids as text of lower-case digits; the node's own document says of a hash in JSON that
    // a reader takes both cases. The seam takes either and KEEPS LOWER CASE: signed-log.ts `replyOf`. The first run
    // against a node does not depend on which of the two a node writes.)
    /** The case as the file has it, and with a root in the header of its proof (`withRoot`): the block's id is then another, and is written and read the same ways. */
    const filed = asking.answers.find((a) => a.proof !== null && a.json.block !== null)!;
    const c = withRoot(filed);
    const reply = (id: string, blockId: string) => replyOf(200, JSON.stringify({ level: "block", outcome: "ok", id, block: { number: c.json.block!.number, id: blockId }, proof: c.json.proof }), 1500);
    /** Every second digit in the other case. */
    const mixed = (text: string) => Array.from(text, (digit, i) => (i % 2 ? digit.toUpperCase() : digit.toLowerCase())).join("");
    const ways = (text: string) =>
        [
            ["upper case", text.toUpperCase()],
            ["lower case", text.toLowerCase()],
            ["both cases within the one id", mixed(text)],
        ] as const;
    it("the file writes that block's id in upper case, and it has letters", () => {
        expect([filed.json.block!.id, filed.json.block!.id === filed.block!.id]).toStrictEqual([filed.block!.id.toUpperCase(), false]);
        // (And so has the id of the block with the root, which the tests below write in each way.)
        expect(c.block!.id === c.block!.id.toUpperCase()).toBe(false);
    });
    it.each(ways(c.block!.id))("the block is kept, with its id in lower case: %s", (_name, blockId) => {
        expect(reply(c.transactionId!, blockId).answer.block).toStrictEqual(c.block);
    });
    it.each(ways(c.block!.id))("and the proof of that reply holds: %s", (_name, blockId) => {
        const noted = reply(c.transactionId!, blockId);
        expect(proofOf(noted, c.transactionId!, noted.answer.block, NOW).proof?.block).toStrictEqual(c.block);
    });
    it.each(ways(c.transactionId!))("the id the node names for the transaction is kept in lower case, and is the id that was sent: %s", (_name, id) => {
        expect(reply(id, c.block!.id).answer.id).toBe(c.transactionId);
    });
    it.each([
        ["a digit short", c.block!.id.slice(1)],
        ["a digit that is no hex digit", `g${c.block!.id.slice(1)}`],
    ] as const)("what is not 64 hex digits is no block's id, and no transaction's: %s", (_name, not) => {
        const noted = reply(not, not);
        expect([noted.answer.block, noted.answer.id]).toStrictEqual([undefined, undefined]);
    });
});

// WHICH ROWS ARE ASKED ABOUT, AND WHEN.

/** The n-th transaction of `sender`: each has its own id. */
const nth = (n: number, sender = "alice") => {
    const tx = packTransaction([{ sender, service: "tokens", method: "transfer", data: Uint8Array.of(n) }], TAPOS, []);
    return { id: hex(sha256(tx)), bytes: packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]) };
};
/** Its row, named "n<n>" and sent at 1000 + n: a higher n is a newer row. `reply`: the node's answer to the push, given the id. */
const rowN = (n: number, reply?: (id: string) => Record<string, unknown>, sender = "alice"): SignedRow => {
    const sent = nth(n, sender);
    return rowOf(`n${n}`, { ...noteOf(sent, reply?.(sent.id)), at: 1000 + n }, sent.bytes, 2000);
};
type Change = { time?: number; blockNum?: number };
/** The same, with the node's proof of a block of that one transaction, checked at 2000. */
const provenN = (n: number, change: Change = {}) =>
    rowN(n, (id) => {
        const made = blockOf(id, change);
        return inBlock(id, made.block, made.proof);
    });
/** The same, with the node's word for that block and no proof. */
const saidN = (n: number, change: Change = {}) => rowN(n, (id) => inBlock(id, blockOf(id, change).block, null));
const storeOf = async (...rows: SignedRow[]) => {
    const store = memorySigned();
    for (const row of rows) await store.put(CHAIN, row);
    return store;
};
const names = (rows: SignedRow[]) => rows.map((row) => row.name);
/** The height of the block every block here is made from. */
const H = A.block.number;

type Given = Uint8Array | AskFailure | undefined;
/** A TRANSPORT THAT WRITES DOWN WHAT IT IS ASKED, and answers as `answers` says (said nothing: "unknown", which changes no row). */
const transport = (answers: (request: ProofRequest, n: number) => Given | Promise<Given> = () => answer("unknown")) => {
    const calls: { request: ProofRequest; account: string }[] = [];
    const ask = async (packed: Uint8Array, account: string) => {
        const request = readRequest(packed)!;
        calls.push({ request, account });
        return (await answers(request, calls.length - 1)) as Uint8Array | AskFailure;
    };
    return { calls, ask };
};
/** An answer that comes when the test gives it. (A test over, one that was not given is a failed request: nothing is left asking.) */
const held: (() => void)[] = [];
const later = () => {
    let give!: (got: Given) => void;
    const answered = new Promise<Given>((resolve) => (give = resolve));
    held.push(() => give({ failed: "request" }));
    return { answered, give };
};
const depsOf = (store: SignedStore, sends: { ask: AskDeps["ask"] }, more: Partial<AskDeps> = {}): AskDeps => ({ chain: async () => CHAIN, store, account: () => "alice", ask: sends.ask, now: () => NOW, ...more });
/** Waits until `check` holds: looked at again and again, for a second at most (what it then throws is the test's failure). */
const seen = (check: () => void) => vi.waitFor(check, { interval: 1 });
const SECOND = 1000;
const DAY = 24 * 60 * 60 * SECOND;
/** A clock that is a day later every time it is read: no row waits by it (the longest wait is a day). */
const ticking = () => {
    let time = NOW;
    return () => (time += DAY);
};
/** A row with its record of asking. */
const askedRow = (n: number, asked: SignedRow["asked"], more: (n: number) => SignedRow = rowN): SignedRow => ({ ...more(n), asked });
/** What each of alice's rows says of when it was asked about, by the row's name. */
const askedIn = async (store: SignedStore) => Object.fromEntries((await store.list(CHAIN, "alice")).map((row) => [row.name, row.asked]));

afterEach(async () => {
    setProofsPage(undefined);
    for (const end of held.splice(0)) end();
    // (The page asks no more: nothing of one test runs into the next.)
    await askSoon();
    vi.unstubAllGlobals();
});

describe("the rows a pass asks about", () => {
    it("the newest first, and at most the bound", async () => {
        const store = await storeOf(...[3, 12, 7, 1, 9, 5, 11, 2, 8, 4, 10, 6].map((n) => rowN(n)));
        expect(names(await dueRows(store, CHAIN, "alice", NOW))).toStrictEqual(["n12", "n11", "n10", "n9", "n8", "n7", "n6", "n5"]);
    });
    it.each([
        [2, ["n3", "n2"]],
        [-1, []],
    ] as const)("at most as many as the caller says: %s", async (most, due) => {
        const store = await storeOf(rowN(1), rowN(2), rowN(3));
        expect(names(await dueRows(store, CHAIN, "alice", NOW, most))).toStrictEqual(due);
    });
    it("only rows that something is sent for: not one the node called final, not one it refused", async () => {
        const final = provenN(2);
        const store = await storeOf(rowN(1), { ...final, proof: { ...final.proof!, final: true } }, rowN(3, (id) => ({ level: "speculative", outcome: "trial_failed", id, error: "no" })), rowN(4));
        expect(names(await dueRows(store, CHAIN, "alice", NOW))).toStrictEqual(["n4", "n1"]);
    });
    it("only the rows of the account", async () => {
        const store = await storeOf(rowN(1), rowN(2, undefined, "bob"), rowN(3));
        expect([names(await dueRows(store, CHAIN, "alice", NOW)), names(await dueRows(store, CHAIN, "bob", NOW))]).toStrictEqual([["n3", "n1"], ["n2"]]);
    });
    it.each([
        [0, 0],
        [1, SECOND],
        [2, 2 * SECOND],
        [3, 4 * SECOND],
        [11, 1024 * SECOND],
        [17, 65536 * SECOND],
        [18, DAY],
        [19, DAY],
        [5000, DAY],
    ])("how long a row is left alone after %s answers in a row that changed nothing: %s ms (a second, doubled each time, a day at most)", (times, wait) => {
        expect(waitAfter(times)).toBe(wait);
    });
    it("a row asked about before is left out until its wait is over, to the millisecond; one whose last answer changed something is asked about again at once", async () => {
        const store = await storeOf(
            rowN(1),
            askedRow(2, { at: NOW - SECOND + 1, times: 1 }),
            askedRow(3, { at: NOW - SECOND, times: 1 }),
            askedRow(4, { at: NOW, times: 0 }),
            askedRow(5, { at: NOW - 4 * SECOND + 1, times: 3 }),
            askedRow(6, { at: NOW - 4 * SECOND, times: 3 }),
        );
        expect(names(await dueRows(store, CHAIN, "alice", NOW))).toStrictEqual(["n6", "n4", "n3", "n1"]);
    });
    describe("after a fork notice that names a block", () => {
        /** n5: its proof is of a block one above the block the node's word was for. */
        const rows = () => {
            const moved = provenN(5, { blockNum: H + 1 });
            return storeOf(provenN(1), provenN(2, { blockNum: H + 1 }), saidN(3, { blockNum: H + 2 }), rowN(4), { ...moved, answer: { ...moved.answer!, block: A.block } });
        };
        it("only the rows said to be in a block above it or of that number, by their proof or else by the node's word; none that names no block", async () => {
            expect(names(await dueRows(await rows(), CHAIN, "alice", NOW, 8, { from: H + 1, heard: NOW }))).toStrictEqual(["n5", "n3", "n2"]);
        });
        it("a row whose block is of that very number is one of them", async () => {
            expect(names(await dueRows(await rows(), CHAIN, "alice", NOW, 8, { from: H, heard: NOW }))).toContain("n1");
        });
        it("each row once for the notice, whatever its wait: one asked about up to the moment the notice was heard is asked about, one asked about since is not", async () => {
            const said = (n: number) => saidN(n, { blockNum: H + 1 });
            const store = await storeOf(said(1), askedRow(2, { at: NOW - 5, times: 40 }, said), askedRow(3, { at: NOW, times: 40 }, said), askedRow(4, { at: NOW + 1, times: 0 }, said));
            expect(names(await dueRows(store, CHAIN, "alice", NOW + 9, 8, { from: H + 1, heard: NOW }))).toStrictEqual(["n3", "n2", "n1"]);
        });
    });
});

describe("the row written after an answer: what the answer changed, and the record of asking", () => {
    it("an answer that changes the row: asked when the request was sent, and no answer yet that changed nothing; the change is taken at the time of the answer", () => {
        const row = { ...saidRow(), asked: { at: 5, times: 7 } };
        const next = answeredRow(row, answer("proof", { block: A.block, final: false, proof: A.packed }), NOW, NOW - 30);
        expect([next.proof?.block, next.proof?.at, next.asked]).toStrictEqual([A.block, NOW, { at: NOW - 30, times: 0 }]);
    });
    it.each([
        ["an answer that changes nothing", () => answer("unknown")],
        ["bytes that are no answer at all", () => Uint8Array.of(1, 2, 3)],
    ] as const)("%s: the row as it was, asked when the request was sent, and one more answer that changed nothing", (_name, got) => {
        const row = provenRow();
        const once = answeredRow(row, got(), NOW, NOW - 30);
        expect(once).toStrictEqual({ ...row, asked: { at: NOW - 30, times: 1 } });
        expect(answeredRow(once, got(), NOW + 50).asked).toStrictEqual({ at: NOW + 50, times: 2 });
    });
});

describe("the record of asking in the rows", () => {
    const asked = async (...writings: SignedRow["asked"][]) => {
        const store = memorySigned();
        for (const each of writings) await store.put(CHAIN, each ? askedRow(1, each) : rowN(1));
        return (await store.list(CHAIN, "alice"))[0].asked;
    };
    it("of two writings the later asking stays, whichever is written last", async () => {
        expect([await asked({ at: 100, times: 2 }, { at: 200, times: 0 }), await asked({ at: 200, times: 0 }, { at: 100, times: 2 })]).toStrictEqual([
            { at: 200, times: 0 },
            { at: 200, times: 0 },
        ]);
    });
    it("of two of the same time, the one that counts more answers that changed nothing", async () => {
        expect([await asked({ at: 200, times: 1 }, { at: 200, times: 3 }), await asked({ at: 200, times: 3 }, { at: 200, times: 1 })]).toStrictEqual([
            { at: 200, times: 3 },
            { at: 200, times: 3 },
        ]);
    });
    it("a writing that has none (the fold of the push's own answer, written again) does not lose it", async () => {
        expect(await asked({ at: 200, times: 3 }, undefined)).toStrictEqual({ at: 200, times: 3 });
    });
});

describe("a pass", () => {
    it("asks about the newest rows, at most eight, in order, each once, as the account that is signed in", async () => {
        const store = await storeOf(...Array.from({ length: 12 }, (_, i) => rowN(i + 1)));
        const sends = transport();
        const pass = await askProofs(depsOf(store, sends));
        expect(sends.calls).toStrictEqual([12, 11, 10, 9, 8, 7, 6, 5].map((n) => ({ request: { id: nth(n).id }, account: "alice" })));
        expect(pass).toStrictEqual({ asked: 8, written: 8 });
    });
    it("EVERY ANSWER IS WRITTEN, readable or not: the row then says when it was asked about, and how often to no end", async () => {
        const store = await storeOf(rowN(1), rowN(2), rowN(3));
        const sends = transport((_request, n) => (n === 1 ? Uint8Array.of(1, 2, 3) : answer("unknown")));
        let time = NOW;
        // (the clock is read at the pass's start, as each request is sent, and as each answer is taken: 10 ms apart here)
        const now = () => (time += 10);
        expect(await askProofs(depsOf(store, sends, { most: 2, now }))).toStrictEqual({ asked: 2, written: 2 });
        expect(await askedIn(store)).toStrictEqual({ n3: { at: NOW + 20, times: 1 }, n2: { at: NOW + 40, times: 1 }, n1: undefined });
    });
    it("EIGHT ROWS THAT NO NODE CAN SAY ANYTHING OF DO NOT HOLD THE EIGHT PLACES: the pass after asks about the ninth, older row; and they are asked about again when their wait is over", async () => {
        const store = await storeOf(...Array.from({ length: 9 }, (_, i) => rowN(i + 1)));
        const passAt = async (now: number) => {
            const sends = transport();
            await askProofs(depsOf(store, sends, { now: () => now }));
            return sends.calls.map((call) => call.request.id);
        };
        const eight = [9, 8, 7, 6, 5, 4, 3, 2].map((n) => nth(n).id);
        expect(await passAt(NOW)).toStrictEqual(eight);
        expect(await passAt(NOW)).toStrictEqual([nth(1).id]);
        expect(await passAt(NOW + SECOND - 1)).toStrictEqual([]);
        expect(await passAt(NOW + SECOND)).toStrictEqual(eight);
        // (the eight now wait two seconds; the ninth's one second is over, and after this answer it waits two as well)
        expect(await passAt(NOW + SECOND)).toStrictEqual([nth(1).id]);
        expect(await passAt(NOW + 3 * SECOND - 1)).toStrictEqual([]);
        expect(await passAt(NOW + 3 * SECOND)).toStrictEqual(eight);
    });
    it("asks about as many as it is made for, where that is fewer", async () => {
        const sends = transport();
        await askProofs(depsOf(await storeOf(rowN(1), rowN(2), rowN(3)), sends, { most: 2 }));
        expect(sends.calls.map((call) => call.request.id)).toStrictEqual([nth(3).id, nth(2).id]);
    });
    it("one request at a time: the next is sent when the one before was answered", async () => {
        const waits = [later(), later(), later()];
        const sends = transport((_request, n) => waits[n].answered);
        const pass = askProofs(depsOf(await storeOf(rowN(1), rowN(2), rowN(3)), sends));
        for (const [n, wait] of waits.entries()) {
            await seen(() => expect(sends.calls.length).toBeGreaterThan(n));
            expect(sends.calls).toHaveLength(n + 1);
            wait.give(answer("unknown"));
        }
        await pass;
    });
    it.each([
        ["a refused session", (): Given => ({ failed: "session" }), "session"],
        ["a failed request", (): Given => ({ failed: "request", why: "offline" }), "request"],
        ["a transport that gives nothing", (): Given => undefined, "request"],
        [
            "a transport that throws",
            (): Given => {
                throw new Error("offline");
            },
            "request",
        ],
    ] as const)("it stops at the first request that is not answered, and writes nothing for it: %s", async (_name, second, stopped) => {
        const sends = transport((_request, n) => (n === 1 ? second() : answer("unknown")));
        const store = await storeOf(rowN(1), rowN(2), rowN(3));
        const pass = await askProofs(depsOf(store, sends));
        expect(sends.calls.map((call) => call.request.id)).toStrictEqual([nth(3).id, nth(2).id]);
        expect(pass).toStrictEqual({ asked: 2, written: 1, stopped });
        expect(await askedIn(store)).toStrictEqual({ n3: { at: NOW, times: 1 }, n2: undefined, n1: undefined });
    });
    it("each answer is written to its row; a row answered final is not asked about again; one that an answer changed is asked about again at once, one that it did not change after its wait", async () => {
        const [one, two, three] = [nth(1), nth(2), nth(3)];
        const store = await storeOf(rowN(1), provenN(2), provenN(3));
        const [was, moved, stays] = [blockOf(two.id), blockOf(two.id, { time: 1_700_000_123 }), blockOf(three.id)];
        const sends = transport((request) =>
            request.id === three.id ? answer("unchanged", { block: stays.block, final: true }) : request.id === two.id ? answer("proof", { block: moved.block, final: false, proof: moved.packed }) : answer("unknown"),
        );
        const pass = await askProofs(depsOf(store, sends));
        expect((await store.list(CHAIN, "alice")).map((row) => [row.name, row.proof?.block.id, row.proof?.at, row.proof?.final, row.withdrawn, row.asked])).toStrictEqual([
            ["n3", stays.block.id, 2000, true, undefined, { at: NOW, times: 0 }],
            ["n2", moved.block.id, NOW, undefined, [{ ...was.block, at: 2000 }], { at: NOW, times: 0 }],
            ["n1", undefined, undefined, undefined, undefined, { at: NOW, times: 1 }],
        ]);
        expect(pass).toStrictEqual({ asked: 3, written: 3 });
        const atOnce = transport();
        await askProofs(depsOf(store, atOnce));
        expect(atOnce.calls.map((call) => call.request)).toStrictEqual([{ id: two.id, block: moved.block.number, have: moved.block.id }]);
        const aSecondOn = transport();
        await askProofs(depsOf(store, aSecondOn, { now: () => NOW + SECOND }));
        expect(aSecondOn.calls.map((call) => call.request)).toStrictEqual([{ id: two.id, block: moved.block.number, have: moved.block.id }, { id: one.id }]);
    });
    it("nobody is signed in: nothing is asked, and nothing is read for it", async () => {
        let read = 0;
        const chain = async () => {
            ++read;
            return CHAIN;
        };
        await askProofs(depsOf(await storeOf(rowN(1)), transport(), { account: () => undefined, chain }));
        expect(read).toBe(0);
    });
    it("the rows asked about are those of who is signed in, and it is asked as that account", async () => {
        const sends = transport();
        await askProofs(depsOf(await storeOf(rowN(1), rowN(2, undefined, "bob"), rowN(3)), sends, { account: async () => "bob" }));
        expect(sends.calls).toStrictEqual([{ request: { id: nth(2, "bob").id }, account: "bob" }]);
    });
    it("a transaction of several senders is asked about as who is signed in, not as its first sender", async () => {
        const among = signedBy("carol", "alice");
        const sends = transport();
        await askProofs(depsOf(await storeOf(rowOf("aa11bb22", noteOf(among, undefined, 200, "alice"), among.bytes, 2000)), sends));
        expect(sends.calls).toStrictEqual([{ request: { id: among.id }, account: "alice" }]);
    });
    it("who is signed in is another during the pass: it stops there", async () => {
        let who = "alice";
        const sends = transport(() => {
            who = "bob";
            return answer("unknown");
        });
        const pass = await askProofs(depsOf(await storeOf(rowN(1), rowN(2), rowN(3)), sends, { account: () => who }));
        expect(sends.calls).toStrictEqual([{ request: { id: nth(3).id }, account: "alice" }]);
        expect(pass).toStrictEqual({ asked: 1, written: 1 });
    });
});

describe("what starts a pass for the page", () => {
    /** A transport whose FIRST answer comes when the test gives it; the others at once. */
    const firstHeld = () => {
        const first = later();
        return { first, sends: transport((_request, n) => (n === 0 ? first.answered : answer("unknown"))) };
    };
    it("one pass at a time, and what came while it ran is ONE more after it, however often it came", async () => {
        const { first, sends } = firstHeld();
        setProofsPage(depsOf(await storeOf(rowN(1)), sends, { now: ticking() }));
        void askSoon();
        await seen(() => expect(sends.calls.length).toBeGreaterThan(0));
        void askSoon();
        void askSoon();
        const idle = askSoon();
        first.give(answer("unknown"));
        await idle;
        expect(sends.calls).toHaveLength(2);
    });
    it("a pass that stopped ends the page's asking: what is owed is not sent after it; what happens next starts a pass again", async () => {
        const { first, sends } = firstHeld();
        setProofsPage(depsOf(await storeOf(rowN(1)), sends));
        void askSoon();
        await seen(() => expect(sends.calls.length).toBeGreaterThan(0));
        const idle = askSoon();
        first.give({ failed: "session" });
        await idle;
        expect(sends.calls).toHaveLength(1);
        await askSoon();
        expect(sends.calls).toHaveLength(2);
    });
    it("a fork notice: the rows said to be in the block it names or above, and no others", async () => {
        const sends = transport();
        setProofsPage(depsOf(await storeOf(provenN(1), provenN(2, { blockNum: H + 1 }), saidN(3, { blockNum: H + 2 }), rowN(4)), sends));
        await forkNoticed(H + 1);
        expect(sends.calls.map((call) => call.request)).toStrictEqual([
            { id: nth(3).id, block: H + 2 },
            { id: nth(2).id, block: H + 1, have: blockOf(nth(2).id, { blockNum: H + 1 }).block.id },
        ]);
    });
    it("of several notices before their pass, the lowest block counts", async () => {
        const { first, sends } = firstHeld();
        setProofsPage(depsOf(await storeOf(provenN(1), provenN(2, { blockNum: H + 1 }), saidN(3, { blockNum: H + 2 })), sends));
        void forkNoticed(H + 2);
        await seen(() => expect(sends.calls.length).toBeGreaterThan(0));
        void forkNoticed(H + 1);
        const idle = forkNoticed(H + 2);
        first.give(answer("unknown"));
        await idle;
        expect(sends.calls.map((call) => call.request.id)).toStrictEqual([nth(3).id, nth(3).id, nth(2).id]);
    });
    it("a notice and an answer's fold, both while a pass runs: each has its pass", async () => {
        const { first, sends } = firstHeld();
        setProofsPage(depsOf(await storeOf(rowN(1), saidN(2, { blockNum: H + 2 })), sends, { now: ticking() }));
        void askSoon();
        await seen(() => expect(sends.calls.length).toBeGreaterThan(0));
        void askSoon();
        const idle = forkNoticed(H + 2);
        first.give(answer("unknown"));
        await idle;
        expect(sends.calls.map((call) => call.request.id)).toStrictEqual([nth(2).id, nth(1).id, nth(2).id, nth(2).id, nth(1).id]);
    });
    it("a notice whose own pass was not answered is not sent again at once, and is not forgotten: its rows are asked about first when the next thing happens", async () => {
        const sends = transport((_request, n) => (n === 0 ? { failed: "request" } : answer("unknown")));
        setProofsPage(depsOf(await storeOf(rowN(1), saidN(2, { blockNum: H + 2 })), sends, { now: ticking() }));
        await forkNoticed(H + 2);
        expect(sends.calls).toHaveLength(1);
        await askSoon();
        expect(sends.calls.map((call) => call.request.id)).toStrictEqual([nth(2).id, nth(2).id, nth(2).id, nth(1).id]);
    });
    it("nor is one that came while a pass ran that was not answered", async () => {
        const { first, sends } = firstHeld();
        setProofsPage(depsOf(await storeOf(rowN(1), saidN(2, { blockNum: H + 2 })), sends, { now: ticking() }));
        void askSoon();
        await seen(() => expect(sends.calls.length).toBeGreaterThan(0));
        const idle = forkNoticed(H + 2);
        first.give({ failed: "request" });
        await idle;
        await askSoon();
        expect(sends.calls.map((call) => call.request.id)).toStrictEqual([nth(2).id, nth(2).id, nth(2).id, nth(1).id]);
    });
    it("a notice whose pass was not answered, and a lower one that came meanwhile: the lowest block counts still", async () => {
        const { first, sends } = firstHeld();
        setProofsPage(depsOf(await storeOf(provenN(2, { blockNum: H + 1 }), saidN(3, { blockNum: H + 2 })), sends));
        void forkNoticed(H + 2);
        await seen(() => expect(sends.calls.length).toBeGreaterThan(0));
        const idle = forkNoticed(H + 1);
        first.give({ failed: "request" });
        await idle;
        await forkNoticed(H + 2);
        expect(sends.calls.map((call) => call.request.id)).toStrictEqual([nth(3).id, nth(3).id, nth(2).id]);
    });
    it("a page with nothing to ask with owes nothing: a notice that came then is not asked about when it has", async () => {
        void forkNoticed(H + 2);
        const sends = transport();
        setProofsPage(depsOf(await storeOf(rowN(1), saidN(2, { blockNum: H + 2 })), sends));
        await askSoon();
        expect(sends.calls.map((call) => call.request.id)).toStrictEqual([nth(2).id, nth(1).id]);
    });
    it("A NOTICE OVER MORE ROWS THAN A PASS ASKS ABOUT: every row said to be at or above its block is asked about ONCE, eight a pass, and the notice ends; the rows then wait as any do; a second notice asks about each of them again", async () => {
        const store = await storeOf(...Array.from({ length: 20 }, (_, i) => saidN(i + 1, { blockNum: H + 1 })), saidN(21));
        // (A transport that gives up after a hundred requests: a notice that did not end would be seen here, not waited for.)
        const sends = transport((_request, n) => (n < 100 ? answer("unknown") : { failed: "request" }));
        setProofsPage(depsOf(store, sends));
        const twenty = Array.from({ length: 20 }, (_, i) => nth(20 - i).id);
        const asked = () => sends.calls.map((call) => call.request.id);
        await forkNoticed(H + 1);
        expect(asked()).toStrictEqual(twenty);
        // (a pass with no notice, at the same time: the twenty wait; the one row below the notice's block was never asked about)
        await askSoon();
        expect(asked()).toStrictEqual([...twenty, nth(21).id]);
        await forkNoticed(H + 1);
        expect(asked()).toStrictEqual([...twenty, nth(21).id, ...twenty]);
    });
    it("a second notice heard while the first's pass runs: the row asked about before it was heard is asked about again for it, the rows asked about after it are not", async () => {
        const store = await storeOf(...Array.from({ length: 9 }, (_, i) => saidN(i + 1, { blockNum: H + 1 })));
        const first = later();
        const sends = transport((_request, n) => (n === 0 ? first.answered : n < 100 ? answer("unknown") : { failed: "request" }));
        let time = NOW;
        setProofsPage(depsOf(store, sends, { now: () => (time += 10) }));
        void forkNoticed(H + 1);
        await seen(() => expect(sends.calls.length).toBeGreaterThan(0));
        const idle = forkNoticed(H + 1);
        first.give(answer("unknown"));
        await idle;
        // (the first's pass asked about the full eight, so another is owed: for both notices, and so as of the later hearing)
        expect(sends.calls.map((call) => call.request.id)).toStrictEqual([9, 8, 7, 6, 5, 4, 3, 2, 9, 1].map((n) => nth(n).id));
    });
    it("a page made to ask about no rows: a notice is one pass that asks about nothing, and ends", async () => {
        const rows = await storeOf(saidN(1, { blockNum: H + 1 }));
        let listed = 0;
        // (A store that gives up after fifty listings: a notice that did not end would be seen here, not waited for.)
        const store = {
            ...rows,
            list: async (...of: Parameters<typeof rows.list>) => {
                if (++listed > 50) throw new Error("no more");
                return rows.list(...of);
            },
        };
        const sends = transport();
        setProofsPage(depsOf(store, sends, { most: 0 }));
        await forkNoticed(H + 1);
        expect([listed, sends.calls.length]).toStrictEqual([1, 0]);
    });
    describe("NOTHING SCHEDULES A PASS", () => {
        /** A page of two rows after its first pass, under a clock the test moves: both rows now wait a second. */
        const waiting = async () => {
            vi.useFakeTimers();
            const sends = transport();
            const clock = { time: NOW };
            setProofsPage(depsOf(await storeOf(rowN(1), rowN(2)), sends, { now: () => clock.time }));
            await askSoon();
            return { sends, clock };
        };
        afterEach(() => void vi.useRealTimers());
        it("a pass leaves no timer behind", async () => {
            await waiting();
            expect(vi.getTimerCount()).toBe(0);
        });
        it("rows that wait are not asked about by the clock alone: an hour on, their wait over thousands of times, nothing more was sent", async () => {
            const { sends, clock } = await waiting();
            clock.time += 3600 * SECOND;
            await vi.advanceTimersByTimeAsync(3600 * SECOND);
            expect(sends.calls).toHaveLength(2);
        });
        it("they are asked about when something else starts a pass after their wait is over", async () => {
            const { sends, clock } = await waiting();
            clock.time += SECOND;
            await askSoon();
            expect(sends.calls).toHaveLength(4);
        });
    });
    it("after an answer's fold: the fold first, then a pass; and whoever ran the fold does not wait for the node", async () => {
        const order: string[] = [];
        const account = () => {
            order.push("pass");
            return "alice";
        };
        const sends = transport(() => later().answered);
        setProofsPage(depsOf(await storeOf(rowN(1)), sends, { account }));
        let folded = false;
        const fold = async () => {
            await Promise.resolve();
            order.push("fold");
        };
        void foldThenAsk(fold).then(() => (folded = true));
        await seen(() => expect(sends.calls.length).toBeGreaterThan(0));
        expect(order.slice(0, 2)).toStrictEqual(["fold", "pass"]);
        await seen(() => expect(folded).toBe(true));
    });
    it("a fold that failed starts no pass, and fails as it did", async () => {
        const order: string[] = [];
        const account = () => {
            order.push("pass");
            return "alice";
        };
        setProofsPage(depsOf(await storeOf(rowN(1)), transport(), { account }));
        const fold = async () => {
            throw new Error("the rows cannot be written");
        };
        await expect(foldThenAsk(fold)).rejects.toThrow("the rows cannot be written");
        expect(order).toStrictEqual([]);
    });
    it("the seam runs it: a push is answered, its note folded, and the row of that push is asked about", async () => {
        vi.stubGlobal("fetch", async () => ({ ok: true, json: async () => CHAIN }));
        const sends = transport();
        setProofsPage(depsOf(browserSigned(), sends));
        noteAnswered(noteSending(MINE.bytes, { path: "plugin", app: "wallet" }), 200, JSON.stringify(inBlock(MINE.id, A.block, A.proof)));
        await seen(() => expect(sends.calls).toStrictEqual([{ request: { id: MINE.id, block: A.block.number, have: A.block.id }, account: "alice" }]));
    });
});

describe("the host's event socket and the passes (host.ts, events.ts)", () => {
    type Fake = SocketLike & { sent: unknown[] };
    /** A HOST WHOSE EVENT SOCKET IS A FAKE, open and subscribed. `say`: the node's word on the connection there is now. */
    const hosted = () => {
        const sockets: Fake[] = [];
        const messages = new WeakMap<ArrayBuffer, unknown>();
        const host = new ClientHost({
            user: "alice",
            chain: CHAIN,
            token: () => "the-token",
            session: 1,
            subscribed: memorySubscribed(),
            broker: () => new Promise(() => undefined),
            loadPlugin: () => new Promise(() => undefined),
            headStamp: async (chain?: (id: string) => void) => (chain?.(CHAIN), 0),
            socket: {
                codec: { pack: (r: unknown) => r, unpack: (data: ArrayBuffer) => messages.get(data), blockEvent: () => undefined },
                accountNumber: () => 1n,
                connect: () => {
                    const fake = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [] as unknown[], close: () => undefined } as unknown as Fake;
                    fake.send = (data: unknown) => void fake.sent.push(data);
                    sockets.push(fake);
                    return fake;
                },
            },
            now: () => NOW,
            // (A lost connection is made again a turn later: no pause is waited out here.)
            setTimeout: (run: () => void) => setTimeout(run, 0),
            clearTimeout: () => undefined,
            log: () => undefined,
        } as unknown as HostDeps);
        const say = (message: unknown) => {
            const data = new ArrayBuffer(1);
            messages.set(data, message);
            sockets.at(-1)!.onmessage!({ data });
        };
        /** The connection there is now opens, and the node says it is subscribed. */
        const subscribed = () => {
            sockets.at(-1)!.onopen!({});
            say({ type: "subscribed", block: H });
        };
        // (The socket is opened as the head's subscription opens it.)
        (host as unknown as { events(): { start(): void } }).events().start();
        subscribed();
        return { sockets, say, subscribed };
    };
    /** n1 in block H, n2 in H + 1 by the node's word, n3 proven in H + 2, n4 in no block yet. */
    const rows = () => storeOf(saidN(1), saidN(2, { blockNum: H + 1 }), provenN(3, { blockNum: H + 2 }), rowN(4));
    const page = async () => {
        const sends = transport();
        setProofsPage(depsOf(await rows(), sends));
        return { sends, ids: () => sends.calls.map((call) => call.request.id) };
    };
    /**
     * WHAT THE SOCKET'S WORD STARTED HAS RUN ITS COURSE: the host's import of the passes, and the passes. (A further
     * notice, of a block above every row, asks about nothing, and its promise ends when the page asks no more.)
     */
    const done = async () => {
        await vi.dynamicImportSettled();
        await forkNoticed(H + 1000);
    };

    it("THE NODE'S FORK NOTICE reaches the passes with the block it names: the rows said to be in that block or above are asked about, and no others", async () => {
        const { sends, ids } = await page();
        hosted().say({ type: "reset", block: H + 1 });
        await seen(() => expect(sends.calls.length).toBeGreaterThanOrEqual(2));
        await done();
        expect(ids()).toStrictEqual([nth(3).id, nth(2).id]);
    });
    it("THE CONNECTION WAS LOST AND SPEAKS AGAIN: a notice may have been missed meanwhile, so every row said to be in a block is asked about, as for a notice that names block 0", async () => {
        const { sends, ids } = await page();
        const h = hosted();
        h.sockets[0].onclose!({ code: 1006 });
        await seen(() => expect(h.sockets).toHaveLength(2));
        h.subscribed();
        await seen(() => expect(sends.calls.length).toBeGreaterThanOrEqual(3));
        await done();
        expect(ids()).toStrictEqual([nth(3).id, nth(2).id, nth(1).id]);
    });
    it("a host's FIRST connection is no such notice: nothing is asked for it", async () => {
        const { sends } = await page();
        hosted();
        await done();
        expect(sends.calls).toHaveLength(0);
    });
});
