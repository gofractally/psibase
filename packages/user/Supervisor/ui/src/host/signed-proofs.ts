// THE SENDER ASKS A NODE FOR THE PROOF THAT A BLOCK HOLDS THEIR TRANSACTION (gofractally/psibase#3278).
//
// A node gives the proof with its answer to a push (./signed-rows.ts keeps it where it checked). This file is for
// what comes after: the sender was away when the answer came, the block is not final yet, or the chain switched
// forks and the block the proof is of is the chain's no longer. The node is asked at `POST /tx_proof` on the
// transact host (packages/system/Transact/PUSH-LEVELS.md, "Asking for the proof"), by the transaction's id, and
// answers with the block the transaction is in and its proof, with the word that nothing changed, or with nothing.
//
// HERE, FIRST: the request's and the answer's records, what is sent for a row, and what an answer makes of a row.
// That part is pure. THEN: which rows are asked about and when (`dueRows`, `askProofs`, and what starts a pass).
// What sends a request is GIVEN to a pass (`AskDeps.ask`): nothing in this file knows a session or an address.
// NOTHING HERE THROWS, and there is no timer: a pass is started by something that happened.
//
// WHAT AN ANSWER MAY DO TO A ROW, and it is all it may do:
//   - give it a proof, which is CHECKED HERE against the id of the bytes that were sent and the block the answer
//     names, as the proof of a push's answer is (./inclusion-proof.ts);
//   - say that the block of its proof is final: THE NODE'S WORD, kept as that (`proof.final`);
//   - withdraw its proof, where the node names another block at that proof's height (`unplaced`).
// AN ANSWER NEVER RECORDS THAT A TRANSACTION IS IN NO BLOCK: "I have nothing for you" is also what a node says to
// whoever may not ask, and of what it no longer keeps.
//
// The proof stays THE SENDER'S OWN ASSURANCE (./inclusion-proof.ts says why it is for nobody else), and the node
// answers only the sender: a signed-in account that is one of the accounts the transaction was sent as.
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";

import * as psio from "../../../../../../external/psio/js/src/index";
import { InclusionProofRecord, checkInclusionProof } from "./inclusion-proof";
import { stateOf } from "./signed-log";
import { PROOF_WORDS, type SignedRow, type SignedStore, filedAs, foldNoted, merged } from "./signed-rows";

const { record, optional } = psio;
const { bool, fixedBytes, u32, utf8 } = psio;

/** A SHA-256, in line. */
const hash = fixedBytes(32);

/**
 * The body of `POST /tx_proof`, as the node side declares it (`TxProofQuery`, packages/system/Transact/include/
 * services/system/RTransact.hpp): the transaction's id; the block to look in, where the node has no record of the
 * id; the id of the block the asker's proof is of.
 */
export const TxProofQueryRecord = record("TxProofQuery", { id: hash, block: optional(u32), have: optional(hash) });
const TxProofBlockRecord = record("TxProofBlock", { number: u32, id: hash });
/**
 * The answer, as the node side declares it (`TxProofAnswer`, the same file): the outcome in a word; the block (of
 * "proof" and "unchanged": the block the transaction is in; of "no_proof" and "over_limit": the block that was
 * looked in); whether that block is irreversible on the node as it answers ("proof", "unchanged"); the proof.
 */
export const TxProofAnswerRecord = record("TxProofAnswer", { outcome: utf8, block: optional(TxProofBlockRecord), final: optional(bool), proof: optional(InclusionProofRecord) });

/** What is asked of a node for one transaction. Ids are 64 lower-case hex digits. */
export type ProofRequest = {
    /** The transaction's id: of the bytes that were sent. */
    id: string;
    /** The number of the block to look in, where the node has no record of the id. */
    block?: number;
    /** The id of the block the row's proof is of: the node then answers "unchanged" while that block holds the transaction. */
    have?: string;
};

/** A node's answer, read. `proof`: the proof's own record, packed (what ./inclusion-proof.ts checks). */
export type ProofAnswer = { outcome: string; block?: { number: number; id: string }; final?: boolean; proof?: Uint8Array };

/** Why nothing was answered: the session was refused (ended, or nobody's), or the request failed. */
export type AskFailure = { failed: "session" | "request"; why?: string };

const HEX64 = /^[0-9a-f]{64}$/;

/** The request as the node takes it: packed. */
export const packRequest = (request: ProofRequest): Uint8Array =>
    TxProofQueryRecord.encodeChecked({ id: hexToBytes(request.id), block: request.block ?? null, have: request.have === undefined ? null : hexToBytes(request.have) });

/** A packed request, read; undefined: the bytes are not one. Never throws. */
export const readRequest = (packed: unknown): ProofRequest | undefined => {
    try {
        if (!(packed instanceof Uint8Array) || !TxProofQueryRecord.validate(packed).ok) return undefined;
        const read = TxProofQueryRecord.decode(packed);
        const request: ProofRequest = { id: bytesToHex(read.id) };
        if (read.block !== null) request.block = read.block;
        if (read.have !== null) request.have = bytesToHex(read.have);
        return request;
    } catch {
        return undefined;
    }
};

/** An answer as a node packs it. */
export const packAnswer = (answer: ProofAnswer): Uint8Array =>
    TxProofAnswerRecord.encodeChecked({
        outcome: answer.outcome,
        block: answer.block ? { number: answer.block.number, id: hexToBytes(answer.block.id) } : null,
        final: answer.final ?? null,
        proof: answer.proof ? InclusionProofRecord.decode(answer.proof) : null,
    });

/**
 * A packed answer, read; undefined: the bytes are not the answer's record. The proof is handed on as its own record,
 * packed again from what was read, for the check. Never throws.
 */
export const readAnswer = (packed: unknown): ProofAnswer | undefined => {
    try {
        if (!(packed instanceof Uint8Array) || !TxProofAnswerRecord.validate(packed).ok) return undefined;
        const read = TxProofAnswerRecord.decode(packed);
        const answer: ProofAnswer = { outcome: read.outcome };
        if (read.block !== null) answer.block = { number: read.block.number, id: bytesToHex(read.block.id) };
        if (read.final !== null) answer.final = read.final;
        if (read.proof !== null) answer.proof = InclusionProofRecord.encodeChecked(read.proof);
        return answer;
    } catch {
        return undefined;
    }
};

/**
 * WHAT IS SENT FOR A ROW, or nothing. `row`: as it is read for who is signed in (its `account` is that account).
 * NOTHING for a row
 *   - that has no id (its bytes could not be read, or were not kept): there is nothing to ask by;
 *   - whose proof the node called final: IT IS NEVER ASKED ABOUT AGAIN;
 *   - that the node refused outright (its word: in no block): nobody is asked to prove what was refused;
 *   - of a transaction the account is not a sender of, as the row's own actions name them: the node answers only a
 *     sender, and anybody else exactly as if the transaction did not exist.
 * OTHERWISE the id, and with it what the row knows:
 *   - it has a proof: the block's number and `have`, that block's id (the node says "unchanged", or gives the proof
 *     of the block the transaction is in now);
 *   - it has only the node's word for a block: that block's number;
 *   - it has neither: the id alone.
 */
export const requestFor = (row: SignedRow): ProofRequest | undefined => {
    if (!HEX64.test(row.id)) return undefined;
    if (row.proof?.final) return undefined;
    if (stateOf(row) === "not-in") return undefined;
    const sender = filedAs(row.account);
    if (row.account === "" || !row.actions.some((action) => filedAs(action.sender) === sender)) return undefined;
    if (row.proof) return { id: row.id, block: row.proof.block.number, have: row.proof.block.id };
    if (row.answer?.block) return { id: row.id, block: row.answer.block.number };
    return { id: row.id };
};

/** What a row says of proofs, as one text: two rows that say the same are the same here. */
const saidOf = (row: SignedRow): string =>
    JSON.stringify([row.proof ? [row.proof.block.id, row.proof.at, row.proof.final === true] : null, row.proofRefused ?? null, row.proofUnchecked ?? null, row.withdrawn ?? null, row.unplaced ?? null]);

/**
 * WHAT AN ANSWER MAKES OF A ROW: the row as it is to be written (the store puts it together with what is there:
 * ./signed-rows.ts `merged`), or undefined where nothing of the row changes. `row`: the row the request was made
 * for (`requestFor`). `got`: what came back, the packed answer or why there is none. `now`: ms. NEVER THROWS.
 *
 *   "proof"       the proof is checked against the row's id and the block the ANSWER names.
 *                 It holds: it is the row's proof, of the block the check found, and `final` where the answer says
 *                 so. (Of another block than the proof the row had: that one's block goes to `withdrawn`.)
 *                 It does not hold: `proofRefused`, the step and why; a proof the row had stays.
 *   "unchanged"   taken only where `have` was sent, and of that same block: `final` where the answer says so, and
 *                 nothing else.
 *   "no_proof"    naming, at the height of the row's proof, a block of ANOTHER id: the proof is withdrawn and the
 *                 row says that where the transaction is now is not known (`unplaced`). Any other "no_proof"
 *                 changes nothing: it is also what is said to one who may not ask.
 *   anything else ("unknown", "not_held", "over_limit", a word this does not know), no answer at all (a refused
 *                 session, a failed request), bytes that are not the answer's record: NOTHING CHANGES.
 */
export const afterAnswer = (row: SignedRow, got: unknown, now: number): SignedRow | undefined => {
    try {
        const sent = requestFor(row);
        if (!sent) return undefined;
        const answer = readAnswer(got);
        if (!answer) return undefined;
        let next: SignedRow | undefined;
        if (answer.outcome === "proof") {
            if (!answer.block || !answer.proof) return undefined;
            const checked = checkInclusionProof(answer.proof, hexToBytes(row.id), answer.block.id);
            if (!checked.proven) next = { ...row, proofRefused: { step: checked.step, why: checked.why.slice(0, PROOF_WORDS), at: now } };
            else {
                const proof: NonNullable<SignedRow["proof"]> = { packed: answer.proof, block: { number: checked.blockNum, id: checked.blockId }, at: now };
                if (answer.final === true) proof.final = true;
                next = { ...row, proof };
            }
        } else if (answer.outcome === "unchanged") {
            // (`have` was sent exactly where the row has a proof: `requestFor`. A row with none has nothing this could say of.)
            const held = row.proof;
            if (!held || answer.block?.id !== held.block.id) return undefined;
            if (answer.final !== true) return undefined;
            next = { ...row, proof: { ...held, final: true } };
        } else if (answer.outcome === "no_proof") {
            if (!row.proof || !answer.block) return undefined;
            if (answer.block.number !== row.proof.block.number || answer.block.id === row.proof.block.id) return undefined;
            next = { ...row, unplaced: { was: row.proof.block.id, named: { number: answer.block.number, id: answer.block.id }, at: now } };
        }
        if (!next) return undefined;
        const written = merged(row, next);
        return saidOf(written) === saidOf(row) ? undefined : written;
    } catch {
        return undefined;
    }
};

// WHICH ROWS ARE ASKED ABOUT, AND WHEN.

/**
 * HOW MANY ROWS ONE PASS ASKS ABOUT, at most. A request costs the node a read of its record of the id, of its head
 * and of at most one block's row, and a "proof" hashes that block once (PUSH-LEVELS.md, "Cost and limits"). They go
 * one after the other, so a pass is never more than this many requests and never two at a time. What a person has
 * that is not final at one moment is what they sent in the last few blocks; a row answered `final` is asked about no
 * more and leaves its place to the next pass.
 */
export const MOST_ASKED = 8;

/** The number of the block a row is said to be in: by its proof, or else by the node's word. */
const heightOf = (row: SignedRow): number | undefined => row.proof?.block.number ?? row.answer?.block?.number;

/**
 * THE ROWS A PASS ASKS ABOUT: the newest rows of `account` (who is signed in) that `requestFor` gives a request for,
 * newest first, at most `most`. From ONE listing of the store (its newest `MOST_LISTED` rows): an older row is not
 * asked about. `from`: the block a fork notice names: then only the rows said to be in a block of that number or
 * above (by their proof, or else by the node's word), and none that names no block.
 */
export const dueRows = async (store: Pick<SignedStore, "list">, chain: string, account: string, most: number = MOST_ASKED, from?: number): Promise<SignedRow[]> => {
    const due = (await store.list(chain, account)).filter((row) => {
        if (!requestFor(row)) return false;
        if (from === undefined) return true;
        const height = heightOf(row);
        return height !== undefined && height >= from;
    });
    return due.slice(0, Math.max(0, most));
};

/** What a pass is made with. */
export type AskDeps = {
    /** This network's chain id. */
    chain(): Promise<string>;
    store: Pick<SignedStore, "list" | "put">;
    /** Who is signed in on this page; undefined: nobody, and nothing is asked. */
    account(): string | undefined | Promise<string | undefined>;
    /**
     * THE TRANSPORT: sends one packed request to the node AS `account`'s session and gives the packed answer, or why
     * there is none (the session was refused; the request failed).
     */
    ask(packed: Uint8Array, account: string): Promise<Uint8Array | AskFailure>;
    /** The time an answer is taken at (default: now). */
    now?(): number;
    /** At most this many rows (default: `MOST_ASKED`). */
    most?: number;
    /** The block a fork notice names (`dueRows`). */
    from?: number;
};

/** What a pass did: how many requests it sent, how many rows it wrote, and why it stopped early, where it did. */
export type Pass = { asked: number; written: number; stopped?: AskFailure["failed"] };

/**
 * ONE PASS: the account's due rows (`dueRows`) are asked about ONE AT A TIME, newest first, and each answer is written
 * to its row (`afterAnswer`; the store puts it together with what is there). IT STOPS AT THE FIRST REQUEST THAT IS
 * NOT ANSWERED: a refused session or a failed request is not tried on the next row. It stops, too, when who is
 * signed in is another than at its start: nobody's rows are asked about as another's session.
 * NEVER THROWS and never rejects: what cannot be read or written ends the pass as a failed request does.
 */
export const askProofs = async (deps: AskDeps): Promise<Pass> => {
    const pass: Pass = { asked: 0, written: 0 };
    try {
        const account = await deps.account();
        if (typeof account !== "string") return pass;
        const chain = await deps.chain();
        for (const row of await dueRows(deps.store, chain, account, deps.most, deps.from)) {
            const request = requestFor(row);
            if (!request) continue;
            if ((await deps.account()) !== account) return pass;
            ++pass.asked;
            const got: unknown = await deps.ask(packRequest(request), account);
            if (!(got instanceof Uint8Array)) {
                pass.stopped = (got as AskFailure | undefined)?.failed === "session" ? "session" : "request";
                return pass;
            }
            const next = afterAnswer(row, got, deps.now?.() ?? Date.now());
            if (!next) continue;
            await deps.store.put(chain, next);
            ++pass.written;
        }
    } catch {
        pass.stopped = "request";
    }
    return pass;
};

/**
 * THIS PAGE'S PASSES. What they are made with is set by the page that has a transport; where none is set NOTHING IS
 * EVER ASKED and nothing is owed (a sign-in page, a test, a page before its transport is there).
 * ONE PASS AT A TIME for the page. What starts a pass while one runs is owed ONE more after it, however often it
 * came. A PASS THAT STOPPED at a request that was not answered ENDS THE PAGE'S ASKING: what is owed is not sent
 * after it, and the node is not asked again before something else happens. (A fork notice is not forgotten for
 * that: its rows are asked about first when the next thing happens.)
 */
let page: AskDeps | undefined;
export const setProofsPage = (deps: AskDeps | undefined): void => void (page = deps);

let busy = false;
let idle: Promise<void> = Promise.resolve();
let owed = false;
let owedFrom: number | undefined;

const passes = async (): Promise<void> => {
    for (;;) {
        const deps = page;
        if (!deps) {
            // (A page with nothing to ask with owes nothing: what it is given later starts from what happens then.)
            owed = false;
            owedFrom = undefined;
            break;
        }
        const from = owedFrom;
        if (from === undefined && !owed) break;
        // (A fork notice's rows first: they are the ones whose proof may be of a block that is the chain's no longer.)
        if (from !== undefined) owedFrom = undefined;
        else owed = false;
        const pass = await askProofs(from === undefined ? deps : { ...deps, from });
        if (pass.stopped) {
            if (from !== undefined) owedFrom = Math.min(owedFrom ?? from, from);
            break;
        }
    }
    // (Nothing waits between the last look at what is owed and this: what comes next starts the passes anew.)
    busy = false;
};
const start = (): Promise<void> => {
    if (!busy) {
        busy = true;
        idle = passes();
    }
    return idle;
};

/**
 * A PASS IS STARTED for this page, or owed after the one that runs. Returns at once; the promise is for whoever
 * wants to know when the page asks no more (no pass runs and none is owed), and never rejects. NEVER THROWS.
 */
export const askSoon = (): Promise<void> => {
    owed = true;
    return start();
};

/**
 * THE NODE'S FORK NOTICE NAMED `block` (the host's event socket hears it: ./events.ts `reset`): the rows said to be in
 * a block of that number or above are asked about (`dueRows`), in a pass of their own. A proof of a block that is
 * the chain's no longer is then replaced or withdrawn by the answer (`afterAnswer`). (The node names the block
 * after which its blocks are other ones: a row of that very block is asked about too, and is answered "unchanged".)
 * Of several notices before a pass the lowest block counts. Returns as `askSoon` does. NEVER THROWS.
 */
export const forkNoticed = (block: number): Promise<void> => {
    owedFrom = Math.min(owedFrom ?? block, block);
    return start();
};

/**
 * WHAT THE SEAM RUNS AFTER AN ANSWER (./signed-log.ts): the notes are folded into the rows, and THEN a pass is
 * started, NOT WAITED FOR: the fold of the next answer does not wait for a node. Rejects as the fold does (and no
 * pass is started then).
 */
export const foldThenAsk = async (fold: () => Promise<unknown> = foldNoted): Promise<void> => {
    await fold();
    void askSoon();
};
