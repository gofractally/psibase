// THE LOG OF WHAT THIS BROWSER SENT TO BE PUT IN A BLOCK: the rows.
//
// A row is one transaction this origin pushed (noted before it left:
// ./signed-log.ts, which says why and where from), filed by
// [chain id, account, time sent, the note's name]:
//   - WHAT WAS SENT, read from the bytes themselves and not from anybody's
//     description of them: the transaction's id (the SHA-256 of the packed
//     `Transaction`), each action's sender, service and method, its header
//     (`tapos`: the expiration or the sequence, the flags, the place of the
//     block it names in the chain's list, the budget for its proofs), how
//     many claims and proofs; and the bytes, where they are no more than
//     `KEPT_BYTES`;
//   - FOR WHOM: the app whose page it was sent for, the account it is filed
//     under (the first action's sender, or who the sender of the push said);
//   - WHAT THE NODE ANSWERED (`answer`): ITS WORD, not a proof. The block it
//     names is where it SAYS the transaction is;
//   - WHAT IS PROVEN TO THE SENDER (`proof`): with that answer the node gives
//     its proof that the block it names holds the transaction
//     (gofractally/psibase#3278). The fold checks it (./inclusion-proof.ts)
//     against `id`, the id of the bytes that were sent, and against the block
//     named, and a row holds only a proof that CHECKED, with the block it is
//     of. One that did not check is a fact of the row too (`proofRefused`),
//     and so is one that could not be checked at all (`proofUnchecked`).
//     IT IS THE SENDER'S OWN ASSURANCE and is for nobody else: it is not made
//     to be shown to a third party, and nothing that pays or convinces one
//     may rely on it (why: the top of ./inclusion-proof.ts). It does not say
//     that the block is final or still the chain's: that stays the node's
//     word.
// It is the person's own record. It is kept when they sign out and read only
// for who is signed in; "Erase what this browser kept" and a change of the
// network's chain remove it (storage-keys.ts). Nothing reads it on a timer.
//
// WHO MAY READ IT: no plugin and no page, except an app the person gave
// leave to (`readers`, by [chain id, account, app]); the leave is written on
// the dock's word only (./signed-dock.ts).
//
// The reading is TOLERANT, unlike the check's (./transaction.ts, which must
// refuse what is not exactly a transaction): the log records what was sent
// whatever it was. Bytes that cannot be read are a row all the same, with
// why (`unread`), no id and no actions.
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";

import * as psio from "../../../../../../external/psio/js/src/index";
import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { accountName, accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { InclusionProofRecord, checkInclusionProof } from "./inclusion-proof";
import { NOTED_PROOF, type Note, type NotedAnswer, type NotedProof, type ProvenBlock, type SignedPath, dropHeld, fromBase64, heldBytes, heldNotes, notedNames, notesOf, readNote, removeNote } from "./signed-log";
import { HOST_SIGNED_DB, HOST_SIGNED_READERS, HOST_SIGNED_STORE } from "./storage-keys";

const { record, list, optional, nested } = psio;
const { bytes, fixedBytes, u8, u16, u64, i64 } = psio;

// As rust/psibase/src/block.rs, and as ./transaction.ts has them for the check (doc/consensus/claims.md).
const Tapos = record("Tapos", { expiration: i64, flags: u16, refBlockIndex: u8, claimBudget: u16 }, { fixed: true });
const Action = record("Action", { sender: u64, service: u64, method: u64, rawData: bytes });
// A claim names the code that checks it by the 32 bytes of that code's hash. THE LOG READS WHAT WAS SENT AS A NODE
// READS IT, by the format's own rule for a record: a claim whose fixed part is longer than the plain form's, by whole
// places that are offsets in order, is read (its known members; what the further places name is dropped), and one
// with a shorter fixed part, or with places that are no such offsets, is no transaction. The check before a signing
// (./transaction.ts) takes the plain form only; this reader does not pack again, on purpose.
const Claim = record("Claim", { verifier: fixedBytes(32), rawData: bytes });
const Transaction = record("Transaction", { tapos: Tapos, actions: list(Action), claims: list(Claim) });
const SignedTransaction = record("SignedTransaction", {
    transaction: nested(Transaction, { deferred: true }),
    proofs: list(bytes),
    subjectiveData: optional(list(bytes)),
});

/** The most bytes of a transaction a row keeps; above it the row says the size and the actions, and not the bytes. */
export const KEPT_BYTES = 16 * 1024;
/** The most rows kept for one account on one network; the oldest go first. */
export const MOST_ROWS = 5000;
/** The most actions a row names (a transaction of more says how many it had). */
export const MOST_ACTIONS = 64;
/** The most rows one reading returns. */
export const MOST_LISTED = 200;
/** For how long a page keeps what it sent in memory while no answer has come: after it, a late answer is added to the row already written. */
export const HELD_FOR_MS = 10 * 60 * 1000;
/** The most blocks of earlier proofs a row names (`withdrawn`); the oldest go first. */
export const MOST_WITHDRAWN = 8;
/** The most of the words for why a proof did not check, or was not checked. */
export const PROOF_WORDS = 200;

export type SignedAction = { sender: string; service: string; method: string; /** The bytes of its arguments. */ size: number };
/** A transaction's header as a row keeps it, its members named as the chain names them (and as a page that reads the log is handed them). */
export type SignedTapos = {
    /** Seconds since the epoch. Of a SEQUENCED transaction (`flags & 2`: common-lib transaction-bytes.ts `SEQUENCED_FLAG`) it is not a time: it is the sender's sequence number. */
    expiration: number;
    /** 1: do not broadcast; 2: sequenced. */
    flags: number;
    /** The place, in the chain's list of recent blocks, of the block the transaction names (which block that is, the header does not say). */
    refBlockIndex: number;
    /** The 16-bit pattern of the budget for the proofs of the transaction's claims; 0 with no claim. */
    claimBudget: number;
};

export type SignedRow = {
    v: 1;
    /** The note's name: with `at`, what the row is known by. */
    name: string;
    /** When it was handed to be sent (ms). */
    at: number;
    path: SignedPath;
    /** The app whose page it was sent for ("": the sender did not say). A page shown inside Home is its own app's. */
    app: string;
    /** The page that showed that app, where it is another's: Home ("home"). (A row noted earlier keeps the name it was noted with.) */
    shell?: string;
    /** The account it is filed under ("": the bytes named none). */
    account: string;
    /** The account the page was told it acts as, in a role. */
    as?: string;
    /** The origin it was posted to. */
    to: string;
    /** The transaction's id, 64 hex digits ("": the bytes could not be read). */
    id: string;
    actions: SignedAction[];
    /** How many actions the transaction had (more than `actions` names, past `MOST_ACTIONS`). */
    actionCount: number;
    tapos?: SignedTapos;
    claims: number;
    proofs: number;
    /** The size of what was sent. */
    size: number;
    /** What was sent, where it is no more than `KEPT_BYTES`. */
    bytes?: Uint8Array;
    /** Why the bytes could not be read as a signed transaction. */
    unread?: string;
    background?: true;
    words?: string;
    answer?: NotedAnswer;
    /**
     * THE SENDER'S OWN ASSURANCE that a block holds this transaction: the node's proof, here only where it CHECKED,
     * against `id` (the id of the bytes that were sent, never the node's word for it) and against the block the node
     * named in the same answer. `packed`: the proof's record as it was checked. `block`: the block it is of.
     * `at`: when it was checked (ms). `final`: THE NODE'S LATER WORD that this block is irreversible, said when it was
     * asked for the proof (./signed-proofs.ts); a proof without it says nothing of whether its block is still the
     * chain's, and a row that has it is not asked about again.
     * It is for the sender and nobody else: not made to be shown to a third party (./inclusion-proof.ts says why).
     */
    proof?: { packed: Uint8Array; block: ProvenBlock; at: number; final?: true };
    /** The node gave a proof and it did NOT check: the step that refused it ("record": it is not the record of a proof at all) and why, and when. */
    proofRefused?: { step: string; why: string; at: number };
    /** The node gave a proof and NOTHING WAS CHECKED: why (it was too long to be kept, or this row has no id to check one against), and when. It says nothing of that proof. */
    proofUnchecked?: { why: string; at: number };
    /**
     * The blocks of earlier proofs that are the row's proof no longer, newest first, at most `MOST_WITHDRAWN`, each
     * with when its proof had been checked: a later proof of ANOTHER block took its place, or a node named another
     * block at its height (`unplaced`).
     */
    withdrawn?: (ProvenBlock & { at: number })[];
    /**
     * WHERE THE TRANSACTION IS NOW IS NOT KNOWN. The row had a proof of the block `was` (its id), and a node that was
     * asked about it named ANOTHER block at that height (`named`: the node's word; `at`: when it said so, ms). The
     * block the proof was of is the chain's no longer by that word, so that proof is withdrawn (its block is in
     * `withdrawn`) and the row has none. It says nothing more: not that the transaction is in no block. A proof that
     * checks afterwards takes this away.
     */
    unplaced?: { was: string; named: ProvenBlock; at: number };
    /**
     * THE RECORD OF ASKING (./signed-proofs.ts): the last request about this row that a node ANSWERED (bytes came
     * back, readable or not): when it was sent (`at`, ms), and how many answers in a row changed nothing of the row
     * (`times`). It bounds how often the row is asked about, and says nothing of the transaction. IT NEVER LEAVES
     * THIS FRAME: what leaves of a row is named in ./signed-reader.ts, and this is not.
     */
    asked?: { at: number; times: number };
};

// (What a reader of a row asks: the node's word in one word, and what is proven to the sender. They are the seam's
// file's, which reads nothing: a reader does not load this file, the transaction's reading and the check, for them.)
export { type ProvenBlock, type SignedProven, type SignedState, idDiffers, provenOf, stateOf } from "./signed-log";

/**
 * The record of a reply's `proof` member, packed: the member is read as psio reads the JSON a node writes (I-JSON:
 * numbers, and bytes as hex of either case; a member the record has not is passed over), and what is packed is the
 * record alone. Throws, in psio's words, for what is not the record.
 */
export const packedProof = (given: unknown): Uint8Array => InclusionProofRecord.jsonToPssz(JSON.stringify(given), "ijson");

const proofWords = (text: string) => text.slice(0, PROOF_WORDS);
const saidOf = (e: unknown) => String((e as Error)?.message ?? e);

/**
 * WHAT THE FOLD MAKES OF THE PROOF AN ANSWER CARRIED (`carried`: the note's, ./signed-log.ts), for a row whose bytes
 * have the id `id` ("": they could not be read, or were not kept) and whose answer named `block` (undefined: none):
 *   nothing carried            nothing;
 *   one too long to be kept,
 *   or no id                   `proofUnchecked`: nothing can be checked, and nothing is said of the proof;
 *   no block named             `proofRefused` at "blockId": a proof is of a block, and it is the block the SAME
 *                              answer names or it is nothing (it is never asked which block it is of);
 *   not the record             `proofRefused` at "record";
 *   the check refuses          `proofRefused` at the check's step, in its words;
 *   the check passes           `proof`, with the record as it was checked and the block the check found.
 * Never throws.
 */
export const proofOf = (carried: NotedProof, id: string, block: { id: string } | undefined, at: number): Pick<SignedRow, "proof" | "proofRefused" | "proofUnchecked"> => {
    if (carried.proof === undefined || carried.proof === null) {
        if (typeof carried.proofOver !== "number") return {};
        const size = carried.proofOver > 0 ? `a proof of ${carried.proofOver} characters, more than the ${NOTED_PROOF} that are kept` : "a proof that could not be kept";
        return { proofUnchecked: { why: proofWords(`the node gave ${size}`), at } };
    }
    if (id === "") return { proofUnchecked: { why: "the node gave a proof, and the bytes that were sent are not here to check it against", at } };
    if (!block) return { proofRefused: { step: "blockId", why: "the node gave a proof and named no block for it to be of", at } };
    try {
        let packed: Uint8Array;
        try {
            packed = packedProof(carried.proof);
        } catch (e) {
            return { proofRefused: { step: "record", why: proofWords(`what the node gave is not the record of a proof: ${saidOf(e)}`), at } };
        }
        const checked = checkInclusionProof(packed, hexToBytes(id), block.id);
        if (!checked.proven) return { proofRefused: { step: checked.step, why: proofWords(checked.why), at } };
        return { proof: { packed, block: { number: checked.blockNum, id: checked.blockId }, at } };
    } catch (e) {
        return { proofUnchecked: { why: proofWords(`the node's proof could not be checked: ${saidOf(e)}`), at } };
    }
};

type Read = Pick<SignedRow, "id" | "actions" | "actionCount" | "tapos" | "claims" | "proofs">;

/** What the bytes are, read tolerantly. Throws, saying what is wrong, for bytes that are not a signed transaction. */
export const readSent = (sent: Uint8Array): Read => {
    if (!SignedTransaction.validate(sent).ok) throw new Error("not a packed signed transaction");
    const signed = SignedTransaction.decode(sent);
    const inner = signed.transaction as Uint8Array;
    if (!Transaction.validate(inner).ok) throw new Error("not a packed transaction");
    const tx = Transaction.decode(inner);
    const actions = tx.actions as { sender: bigint; service: bigint; method: bigint; rawData: Uint8Array }[];
    const tapos = tx.tapos as { expiration: bigint; flags: number; refBlockIndex: number; claimBudget: number };
    return {
        id: bytesToHex(sha256(inner)),
        actions: actions.slice(0, MOST_ACTIONS).map((a) => ({
            sender: accountName(a.sender),
            service: accountName(a.service),
            method: psio.numberToMethod(a.method),
            size: a.rawData.length,
        })),
        actionCount: actions.length,
        tapos: { expiration: Number(tapos.expiration), flags: tapos.flags, refBlockIndex: tapos.refBlockIndex, claimBudget: tapos.claimBudget },
        claims: (tx.claims as unknown[]).length,
        proofs: (signed.proofs as unknown[]).length,
    };
};

/**
 * THE KEY AN ACCOUNT'S ROWS ARE UNDER: the one text of its number. A row is filed for whom a page said, by name
 * (`person`), or else for the sender its bytes name, which is a NUMBER; and it is read for who is signed in, by
 * name. A name too long to be spelled in its number is a hash of it there, and the text of such a number is "#" and
 * 13 characters (the account codec): that text and the name are one account, and both give this key. A short name
 * is its own key. (A text that is no account's is its own key too, and nobody is signed in as it.)
 */
export const filedAs = (account: string): string => {
    const number = accountNumberFromString(account);
    return (number !== 0n && accountName(number)) || account;
};

/**
 * A row as it is handed to whoever read it for `account`: under the name they asked by (it may have been filed under
 * the text of the number), and with that name where an action's sender is the same number: the bytes hold the number,
 * and who asked by a name that makes that number is who it is. (Nobody else's name is spelled: Accounts is not asked.)
 */
const asked = (row: SignedRow, account: string): SignedRow => {
    const key = filedAs(account);
    const spell = key !== account && row.actions.some((action) => action.sender === key);
    if (row.account === account && !spell) return row;
    return { ...row, account, ...(spell ? { actions: row.actions.map((action) => (action.sender === key ? { ...action, sender: account } : action)) } : {}) };
};

/**
 * The row of a note and the bytes it was written for (`sent`: absent where neither the note nor a page holds them).
 * `now`: the time a proof the answer carried is checked at.
 */
export const rowOf = (name: string, note: Note, sent: Uint8Array | undefined, now: number = Date.now()): SignedRow => {
    const row: SignedRow = { v: 1, name, at: note.at, path: note.path, app: note.app ?? "", account: note.person ?? "", to: note.to ?? "", id: "", actions: [], actionCount: 0, claims: 0, proofs: 0, size: note.size };
    if (note.shell) row.shell = note.shell;
    if (note.as) row.as = note.as;
    if (note.background) row.background = true;
    if (note.words) row.words = note.words;
    if (note.answer) row.answer = note.answer;
    if (!sent) row.unread = "the bytes were not kept (the page that sent it ended first)";
    else {
        try {
            Object.assign(row, readSent(sent));
            if (!row.account) row.account = row.actions[0]?.sender ?? "";
        } catch (e) {
            row.unread = String((e as Error)?.message ?? e).slice(0, 200);
        }
        if (sent.length <= KEPT_BYTES) row.bytes = sent;
    }
    // (After the bytes are read: a proof is checked against THEIR id, and against the block the same answer names.)
    Object.assign(row, proofOf(note, row.id, note.answer?.block, now));
    return row;
};

type Proofs = Pick<SignedRow, "proof" | "proofRefused" | "proofUnchecked" | "withdrawn" | "unplaced">;
/** The later of two that each say when; of two of the same time, the second. */
const laterOf = <T extends { at: number }>(first: T | undefined, second: T | undefined): T | undefined => (!first ? second : !second ? first : second.at >= first.at ? second : first);

/**
 * What two writings of a row say of proofs, as one:
 *   - a proof is never lost to a writing that has none;
 *   - of two proofs of the SAME block the one checked first stays (and what either says of that block being final);
 *   - of two proofs of DIFFERENT blocks the one checked later is the proof, and the other's block is `withdrawn`
 *     (newest first, each once, at most `MOST_WITHDRAWN`);
 *   - a proof that did not check, or was not checked, never takes the place of a proof; the later of two such stays;
 *     and a proof clears those of an earlier time than it (one of a later time stays beside it);
 *   - `unplaced` (a node named another block at the height of the proof of block `was`) WITHDRAWS THAT PROOF: the
 *     proof of that block, checked no later than the node said so, goes to `withdrawn` and the row has none. Not a
 *     proof of a block the node called final, and not a proof checked afterwards. While the row has no proof
 *     `unplaced` stays, the later of two; a proof that stands takes it away.
 */
const proofsOf = (there: SignedRow, row: SignedRow): Proofs => {
    const out: Proofs = {};
    const gone = [...(there.withdrawn ?? []), ...(row.withdrawn ?? [])];
    const [a, b] = [there.proof, row.proof];
    if (a && b && a.block.id !== b.block.id) {
        const [kept, left] = b.at >= a.at ? [b, a] : [a, b];
        out.proof = kept;
        gone.push({ number: left.block.number, id: left.block.id, at: left.at });
    } else if (a && b) {
        const first = b.at < a.at ? b : a;
        out.proof = a.final || b.final ? { ...first, final: true } : first;
    } else if (a ?? b) out.proof = a ?? b;
    const unplaced = laterOf(there.unplaced, row.unplaced);
    if (unplaced) {
        const held = out.proof;
        if (held && held.block.id === unplaced.was && !held.final && !(held.at > unplaced.at)) {
            gone.push({ number: held.block.number, id: held.block.id, at: held.at });
            delete out.proof;
        }
        if (!out.proof) out.unplaced = unplaced;
    }
    const stands = out.proof;
    const seen = new Set<string>();
    const withdrawn = gone
        .sort((x, y) => y.at - x.at)
        .filter((one) => {
            // (The proof that stands is not one that went: a writing that withdrew it met one that says its block is final.)
            if (stands && one.id === stands.block.id && one.at === stands.at) return false;
            const key = `${one.id} ${one.at}`;
            if (seen.has(key)) return false;
            seen.add(key);
            return true;
        })
        .slice(0, MOST_WITHDRAWN);
    if (withdrawn.length > 0) out.withdrawn = withdrawn;
    const since = Math.max(a?.at ?? Number.NEGATIVE_INFINITY, b?.at ?? Number.NEGATIVE_INFINITY);
    const refused = laterOf(there.proofRefused, row.proofRefused);
    if (refused && !(refused.at < since)) out.proofRefused = refused;
    const unchecked = laterOf(there.proofUnchecked, row.proofUnchecked);
    if (unchecked && !(unchecked.at < since)) out.proofUnchecked = unchecked;
    return out;
};

/**
 * A row written again (its answer came after a first folding, or two pages folded the same note): what was READ of
 * the transaction is never lost to a later writing that could not read it, an answer is never lost to one that
 * has none, and what the two say of proofs is put together (`proofsOf`). Of two records of asking the LATER stays;
 * of two of the same time, the one that counts more answers that changed nothing.
 */
export const merged = (there: SignedRow | undefined, row: SignedRow): SignedRow => {
    if (!there) return row;
    const base = row.id !== "" || there.id === "" ? row : { ...there, app: row.app || there.app };
    const answer = row.answer ?? there.answer;
    const { proof: _proof, proofRefused: _refused, proofUnchecked: _unchecked, withdrawn: _withdrawn, unplaced: _unplaced, asked: _asked, ...rest } = answer ? { ...base, answer } : base;
    const [a, b] = [there.asked, row.asked];
    const asked = !a ? b : !b ? a : b.at > a.at || (b.at === a.at && b.times >= a.times) ? b : a;
    return asked ? { ...rest, ...proofsOf(there, row), asked } : { ...rest, ...proofsOf(there, row) };
};

/**
 * AN APP THAT ASKED TO READ THE PERSON'S ROWS, as the dock's settings show it. A line is [chain, account, app]:
 *   no line        the app never asked: its first reading from a page in the dock is put to the person (signed-ask.ts);
 *   allowed false  the person was asked and did not give leave, or took it back: nothing is read;
 *   allowed true   the person gave leave, in the question or by the switch.
 * `at`: when the line was last written (ms). ONLY A LINE THAT SAYS `allowed: true` LETS ANYTHING BE READ.
 */
export type Reader = { app: string; allowed: boolean; at: number };

export type SignedStore = {
    /** Writes a row under [chain, its account, its time, its name], `merged` with what is there. */
    put(chain: string, row: SignedRow): Promise<void>;
    /** The account's rows, newest first: those sent before `before` (ms; absent: all), at most `limit` (and `MOST_LISTED`). */
    list(chain: string, account: string, options?: { before?: number; limit?: number }): Promise<SignedRow[]>;
    /** One row by its time and name; undefined: none. */
    get(chain: string, account: string, at: number, name: string): Promise<SignedRow | undefined>;
    /** Removes the account's oldest rows beyond `most`; says how many went. */
    trim(chain: string, account: string, most: number): Promise<number>;
    /** The apps that asked, of this account on this network, by name: those with leave and those without. */
    readers(chain: string, account: string): Promise<Reader[]>;
    /** The app's line; undefined: it never asked. */
    reader(chain: string, account: string, app: string): Promise<Reader | undefined>;
    /**
     * Writes the app's line. Leave given again keeps the time it was given; leave refused or taken back is written
     * with the time each time (it is what an app's asking again is held to: signed-ask.ts). Rejects for what is not an app.
     */
    setReader(chain: string, account: string, app: string, allowed: boolean): Promise<void>;
    /** Removes the app's line: as if it never asked. (A developer's and a test's; the dock has no action for it.) */
    forgetReader(chain: string, account: string, app: string): Promise<void>;
    mayRead(chain: string, account: string, app: string): Promise<boolean>;
    /** `changed` is called after every writing of a line, here or in another context of this origin. Returns how to stop. */
    watch(changed: () => void): () => void;
};

/** How a writing of a line is said to the other contexts of this origin, and heard from them. */
export type Told = { post(): void; listen(heard: () => void): void };
/** This origin's BroadcastChannel of the database's name; none where the context has no such thing. */
const broadcast = (): Told | undefined => {
    if (typeof BroadcastChannel === "undefined") return undefined;
    const channel = new BroadcastChannel(HOST_SIGNED_DB);
    return { post: () => channel.postMessage(0), listen: (heard) => channel.addEventListener("message", () => heard()) };
};
/** Who watches in this context, and the other contexts (reached when first written or watched). As background-store.ts. */
const watchers = (make: () => Told | undefined) => {
    const mine = new Set<() => void>();
    let others: Told | undefined;
    let made = false;
    const tell = () => mine.forEach((changed) => changed());
    const reach = () => {
        if (made) return others;
        made = true;
        try {
            others = make();
            others?.listen(tell);
        } catch {
            others = undefined;
        }
        return others;
    };
    return {
        wrote: () => {
            reach()?.post();
            tell();
        },
        watch: (changed: () => void) => {
            reach();
            mine.add(changed);
            return () => void mine.delete(changed);
        },
    };
};
/** A line as it is read: only `allowed: true` is leave. */
const readerOf = (app: string, value: unknown): Reader => {
    const kept = (value ?? {}) as { allowed?: unknown; at?: unknown };
    return { app, allowed: kept.allowed === true, at: Number(kept.at) || 0 };
};

const APP = appNamePattern;
/** Whether `name` can be an app's (an account's). */
export const isApp = (name: unknown): name is string => typeof name === "string" && APP.test(name);
const checkApp = (app: string) => {
    if (!isApp(app)) throw new Error(`${String(app)} is not an app`);
};
const limitOf = (limit: number | undefined) => (typeof limit === "number" && Number.isSafeInteger(limit) && limit > 0 ? Math.min(limit, MOST_LISTED) : MOST_LISTED);

const open = (idb: IDBFactory) =>
    new Promise<IDBDatabase>((resolve, reject) => {
        const request = idb.open(HOST_SIGNED_DB, 1);
        request.onupgradeneeded = () => {
            request.result.createObjectStore(HOST_SIGNED_STORE);
            request.result.createObjectStore(HOST_SIGNED_READERS);
        };
        request.onerror = () => reject(request.error ?? new Error("the log of what was sent could not be opened"));
        request.onblocked = () => reject(new Error("the log of what was sent is being removed"));
        request.onsuccess = () => {
            const db = request.result;
            db.onversionchange = () => db.close();
            resolve(db);
        };
    });

/** The store in IndexedDB. Each use opens, does one thing in one transaction, and closes. */
export const idbSigned = (idb: IDBFactory, told: () => Told | undefined = broadcast): SignedStore => {
    const { wrote, watch } = watchers(told);
    /** One transaction on one of the two stores: `run` starts its requests and may set what is resolved with. */
    const inStore = async <T>(name: string, mode: IDBTransactionMode, run: (store: IDBObjectStore, done: (value: T) => void) => void): Promise<T> => {
        const db = await open(idb);
        try {
            return await new Promise<T>((resolve, reject) => {
                let value: T;
                const tx = db.transaction(name, mode);
                run(tx.objectStore(name), (v) => void (value = v));
                tx.oncomplete = () => resolve(value);
                tx.onerror = tx.onabort = () => reject(tx.error ?? new Error("the log of what was sent could not be used"));
            });
        } finally {
            db.close();
        }
    };
    // (An array sorts after every number and string: the account's rows are between these two.)
    // (Under the account's key, `filedAs`: a row filed by its sender's number is found by the person's name.)
    const ofAccount = (chain: string, account: string, before?: number) => {
        const key = filedAs(account);
        return typeof before === "number" ? IDBKeyRange.bound([chain, key], [chain, key, before], false, true) : IDBKeyRange.bound([chain, key], [chain, key, []]);
    };
    return {
        put: (chain, row) =>
            inStore<void>(HOST_SIGNED_STORE, "readwrite", (store) => {
                const key = [chain, filedAs(row.account), row.at, row.name];
                const there = store.get(key);
                there.onsuccess = () => void store.put(merged(there.result as SignedRow | undefined, row), key);
            }),
        list: (chain, account, options = {}) =>
            inStore<SignedRow[]>(HOST_SIGNED_STORE, "readonly", (store, done) => {
                const rows: SignedRow[] = [];
                const most = limitOf(options.limit);
                done(rows);
                const cursor = store.openCursor(ofAccount(chain, account, options.before), "prev");
                cursor.onsuccess = () => {
                    const at = cursor.result;
                    if (!at || rows.length >= most) return;
                    rows.push(asked(at.value as SignedRow, account));
                    at.continue();
                };
            }),
        get: (chain, account, at, name) =>
            inStore<SignedRow | undefined>(HOST_SIGNED_STORE, "readonly", (store, done) => {
                const got = store.get([chain, filedAs(account), at, name]);
                got.onsuccess = () => done(got.result ? asked(got.result as SignedRow, account) : undefined);
            }),
        trim: (chain, account, most) =>
            inStore<number>(HOST_SIGNED_STORE, "readwrite", (store, done) => {
                done(0);
                const range = ofAccount(chain, account);
                const count = store.count(range);
                count.onsuccess = () => {
                    let over = count.result - most;
                    if (over <= 0) return;
                    done(over);
                    const cursor = store.openKeyCursor(range);
                    cursor.onsuccess = () => {
                        const at = cursor.result;
                        if (!at || over <= 0) return;
                        store.delete(at.primaryKey);
                        --over;
                        at.continue();
                    };
                };
            }),
        readers: (chain, account) =>
            inStore<Reader[]>(HOST_SIGNED_READERS, "readonly", (store, done) => {
                const found: Reader[] = [];
                done(found);
                const cursor = store.openCursor(ofAccount(chain, account));
                cursor.onsuccess = () => {
                    const at = cursor.result;
                    if (!at) return;
                    found.push(readerOf(String((at.key as unknown[])[2]), at.value));
                    at.continue();
                };
            }),
        reader: (chain, account, app) =>
            inStore<Reader | undefined>(HOST_SIGNED_READERS, "readonly", (store, done) => {
                const there = store.get([chain, filedAs(account), app]);
                there.onsuccess = () => done(there.result === undefined ? undefined : readerOf(app, there.result));
            }),
        setReader: async (chain, account, app, allowed) => {
            checkApp(app);
            await inStore<void>(HOST_SIGNED_READERS, "readwrite", (store) => {
                const key = [chain, filedAs(account), app];
                const there = store.get(key);
                there.onsuccess = () => {
                    // (Leave that is there keeps the time it was given.)
                    if (allowed && there.result !== undefined && readerOf(app, there.result).allowed) return;
                    store.put({ allowed, at: Date.now() }, key);
                };
            });
            wrote();
        },
        forgetReader: async (chain, account, app) => {
            checkApp(app);
            await inStore<void>(HOST_SIGNED_READERS, "readwrite", (store) => void store.delete([chain, filedAs(account), app]));
            wrote();
        },
        mayRead: (chain, account, app) =>
            inStore<boolean>(HOST_SIGNED_READERS, "readonly", (store, done) => {
                done(false);
                const there = store.get([chain, filedAs(account), app]);
                there.onsuccess = () => done(there.result !== undefined && readerOf(app, there.result).allowed);
            }),
        watch,
    };
};

/** The same in memory: for tests, and for a context with no IndexedDB (nothing is kept there, and nobody may read). */
export const memorySigned = (): SignedStore => {
    const rows = new Map<string, { chain: string; row: SignedRow }>();
    const leave = new Map<string, { chain: string; account: string; app: string; allowed: boolean; at: number }>();
    const { wrote, watch } = watchers(() => undefined);
    const key = (...parts: (string | number)[]) => JSON.stringify(parts);
    const newest = (a: SignedRow, b: SignedRow) => (a.at !== b.at ? b.at - a.at : a.name < b.name ? 1 : a.name > b.name ? -1 : 0);
    const of = (chain: string, account: string) => [...rows.values()].filter((r) => r.chain === chain && filedAs(r.row.account) === filedAs(account)).map((r) => asked(r.row, account));
    return {
        put: async (chain, row) => {
            const k = key(chain, filedAs(row.account), row.at, row.name);
            rows.set(k, { chain, row: merged(rows.get(k)?.row, row) });
        },
        list: async (chain, account, options = {}) =>
            of(chain, account)
                .filter((r) => options.before === undefined || r.at < options.before)
                .sort(newest)
                .slice(0, limitOf(options.limit)),
        get: async (chain, account, at, name) => {
            const row = rows.get(key(chain, filedAs(account), at, name))?.row;
            return row ? asked(row, account) : undefined;
        },
        trim: async (chain, account, most) => {
            const old = of(chain, account).sort(newest).slice(Math.max(0, most));
            for (const r of old) rows.delete(key(chain, filedAs(account), r.at, r.name));
            return old.length;
        },
        readers: async (chain, account) =>
            [...leave.values()]
                .filter((l) => l.chain === chain && l.account === filedAs(account))
                .map(({ app, allowed, at }) => ({ app, allowed, at }))
                .sort((a, b) => (a.app < b.app ? -1 : a.app > b.app ? 1 : 0)),
        reader: async (chain, account, app) => {
            const there = leave.get(key(chain, filedAs(account), app));
            return there && { app, allowed: there.allowed, at: there.at };
        },
        setReader: async (chain, account, app, allowed) => {
            checkApp(app);
            const k = key(chain, filedAs(account), app);
            if (!(allowed && leave.get(k)?.allowed)) leave.set(k, { chain, account: filedAs(account), app, allowed, at: Date.now() });
            wrote();
        },
        forgetReader: async (chain, account, app) => {
            checkApp(app);
            leave.delete(key(chain, filedAs(account), app));
            wrote();
        },
        mayRead: async (chain, account, app) => leave.get(key(chain, filedAs(account), app))?.allowed === true,
        watch,
    };
};

/**
 * This network's chain id, asked of the node once for this page (as host-entry.ts asks it) AND OF THE NODE ITSELF: no
 * answer kept by the browser from before is taken (`no-store`), since the rows are filed under what this says. The
 * page's notes are told it (./signed-log.ts `notesOf`).
 */
let chainOfPage: Promise<string> | undefined;
const pageChain = (): Promise<string> =>
    (chainOfPage ??= fetch("/common/chainid", { credentials: "same-origin", cache: "no-store" })
        .then(async (r) => {
            const id: unknown = r.ok ? await r.json() : undefined;
            if (typeof id !== "string" || id === "") throw new Error("the network did not say which chain it is");
            notesOf(id);
            return id;
        })
        .catch((e) => {
            chainOfPage = undefined;
            throw e;
        }));

/** The store of this browser; where there is no IndexedDB, one in this page's memory. */
let pageStore: SignedStore | undefined;
export const browserSigned = (): SignedStore => (pageStore ??= globalThis.indexedDB ? idbSigned(globalThis.indexedDB) : memorySigned());

export type FoldDeps = { chain(): Promise<string>; store: SignedStore; notes?: Storage; most?: number; /** The time a proof is checked at (default: now). */ now?(): number };

/**
 * EVERY NOTE OF THIS CHAIN BECOMES A ROW (or is written over its row, when its answer came after a first folding),
 * and is then removed: the notes in the store, of whatever page, and those this page could not write there. A note
 * with no answer is folded too (its row says "sent"); the page that waits for the answer writes the note again when
 * it comes, and it is folded again. Then each account written to is trimmed to `MOST_ROWS`.
 * A NOTE OF ANOTHER CHAIN, OR ONE THAT NAMES NONE, IS NEITHER FILED NOR REMOVED. The store the notes wait in is this
 * address's, and the chain that answers at an address can be another one than when a note was written: filed here,
 * such a note would be a row of this chain's log for a transaction this chain was never sent. It stays where it is;
 * "Erase what this browser kept" removes it (storage-keys.ts `eraseHostKept`). One note names no chain and is taken
 * all the same: a note THIS PAGE wrote and still holds, from before it was told its chain: it is of the chain this
 * page is on.
 * Returns how many rows were written. Rejects if the rows cannot be written (the notes stay).
 */
export const foldNoted = async (deps: FoldDeps = { chain: pageChain, store: browserSigned() }): Promise<number> => {
    const held = new Map(heldNotes());
    const names = [...new Set([...notedNames(deps.notes), ...held.keys()])];
    if (names.length === 0) return 0;
    const chain = await deps.chain();
    const touched = new Set<string>();
    let written = 0;
    for (const name of names) {
        // (The store's is the later writing where both are there: the page that sent it writes the answer to both.)
        const kept = readNote(name, deps.notes);
        const note = kept ?? held.get(name);
        if (!note) {
            // Not a note (another form, or damaged): it is not one this can ever fold.
            removeNote(name, deps.notes);
            continue;
        }
        const own = held.get(name);
        if (!(note.chain === chain || (note.chain === undefined && own !== undefined))) continue;
        // (This page's own note says its chain from its next writing: the answer's, which may come after this fold.)
        if (own && own.chain === undefined) own.chain = chain;
        let sent = heldBytes(name);
        if (!sent && note.bytes !== undefined) {
            try {
                sent = fromBase64(note.bytes);
            } catch {
                sent = undefined;
            }
        }
        const row = rowOf(name, note, sent, deps.now?.() ?? Date.now());
        await deps.store.put(chain, row);
        ++written;
        touched.add(row.account);
        // Only what was folded is removed: a note written again meanwhile (its answer came) stays for the next fold.
        const now = readNote(name, deps.notes);
        if (!now || JSON.stringify(now) === JSON.stringify(note)) removeNote(name, deps.notes);
        // (This page keeps the bytes of a note that waits for its answer; not for ever.)
        if (note.answer || Date.now() - note.at > HELD_FOR_MS) dropHeld(name);
    }
    for (const account of touched) await deps.store.trim(chain, account, deps.most ?? MOST_ROWS);
    return written;
};
