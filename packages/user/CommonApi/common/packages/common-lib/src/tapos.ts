// A TRANSACTION'S HEADER, as a signer in a page builds it
// (gofractally/psibase#2512; doc/consensus/claims.md). This module takes
// the bytes of the form from transaction-bytes.ts and the words of one
// refusal from refusal.ts, which import nothing, and the head's reader
// from signing-head.ts, which imports the format library: it loads where
// that library loads (a page's build, vitest), not under plain `node`.
//
// AN ENTRY OF ITS OWN: `./tapos` in package.json, built as dist/tapos.js
// (vite.tapos.config.ts). The library's main entry (index.ts) exports
// nothing of this module or of signing-head.ts and imports neither, so
// that the served main bundle does not carry the format library for the
// one record a signer reads. A signer imports this module; the head's
// reader is handed on from here.
//
// The node's `GET /common/tapos/head` answers ONE packed record, the
// signing head (`SigningHead`: signing-head.ts `readSigningHead`):
// the head block's number and time, the block a signer names and its
// index, that block's whole id, and the pair the budget for proofs is
// counted in. A signer reads it ONCE for one signing, after the person
// said yes, and builds, signs and sends for that one answer.
//
// A header names that block by its index, states the budget for the proofs
// of its signatures, and is counted from the head's TIME, never from this
// computer's clock, in one of two modes, which the signer chooses per
// transaction:
//
// HASH (`hashTapos`): for software that signs and sends at once, and for an
// account that several parties send from at once. `expiration` is a time,
// HASH_SIGN_AHEAD_SECONDS after the head's; the chain takes none that
// expires more than 10 seconds after the block that takes it.
//
// SEQUENCED (`sequencedTapos`): for anything a person confirms (a passkey
// or hardware prompt, a press after reading). The `expiration` field
// carries a sequence number of the account that sends the FIRST action:
// max(the head's time in seconds, the last one signed here for the
// account + 1). It must be above the account's last and at most 3600 above
// the block's time. The transaction is good for 120 blocks after its
// reference block.
//
// What a key signs for the packed transaction is `whatAKeySigns(packed,
// head)` of transaction-bytes.ts, with the same head, and nothing else.
//
// ITS TESTS run under vitest, in the Supervisor page's suite:
// packages/user/Supervisor/ui/src/common-lib-tapos.test.ts.
import { limitDoesNotCover } from "./refusal";
import { type SigningHead, readSigningHead } from "./signing-head";
import { DO_NOT_BROADCAST_FLAG, HASH_SIGN_AHEAD_SECONDS, SEQUENCED_FLAG, signatureBudget } from "./transaction-bytes";

/** The flags of a header and the life of a hash-mode transaction: defined once, with the bytes. */
export { DO_NOT_BROADCAST_FLAG, HASH_SIGN_AHEAD_SECONDS, SEQUENCED_FLAG };
/** The head a signer reads and its one reader (signing-head.ts), handed on: this entry is where a page takes them. */
export { type SigningHead, readSigningHead };

/** A transaction's header, as `/common/pack/Transaction` reads it. */
export type Tapos = {
    /** A time; of a sequenced transaction, its sequence written as the time that many seconds after 1970. */
    expiration: string;
    flags: number;
    /** The index of the block the signing head names. */
    refBlockIndex: number;
    /** The 16-bit pattern of the budget for the proofs of the transaction's claims; 0 with no claim. */
    claimBudget: number;
};

/** A sequence may be at most this far above the block's time in seconds. */
export const MAX_SEQUENCE_AHEAD = 3600;

/** What is said of a chain that has no head block yet (the node's 404): its own outcome, not an answer that could not be read. */
export const NO_HEAD_YET = "the chain has no head block yet";
const NO_HEAD = "the network did not say where its chain is";

/** `seconds` since 1970 as a header's `expiration` is written. */
export const timeText = (seconds: number): string => new Date(seconds * 1000).toISOString().replace(/\.\d+Z$/, "Z");

/**
 * Asks the node at `baseUrl` (this page's host if empty) for its signing head. Never answered from a cache.
 * Throws `NO_HEAD_YET` where the chain has no head block yet (404); that the network did not say where its chain
 * is, with the status, for any other answer but 200; and the same with the reader's words for a 200 whose bytes
 * are not the packed record or contradict themselves. There is no other source of the block to sign for.
 */
export const fetchHead = async (baseUrl = ""): Promise<SigningHead> => {
    const reply = await fetch(baseUrl.replace(/\/+$/, "") + "/common/tapos/head", { cache: "no-store" });
    if (reply.status === 404) throw new Error(NO_HEAD_YET);
    if (reply.status !== 200) throw new Error(`${NO_HEAD} (${reply.status})`);
    const packed = new Uint8Array(await reply.arrayBuffer());
    try {
        return readSigningHead(packed);
    } catch (e) {
        throw new Error(`${NO_HEAD}: ${(e as Error).message}`);
    }
};

/**
 * The budget a header states for the proofs of `signatures` signatures under the head's pair: 0 for none. Throws,
 * in the words every signer uses, where the chain's limit does not cover them: a transaction is never signed with
 * a budget of 0 in the place of the one it needs.
 */
export const budgetFor = (head: SigningHead, signatures: number): number => {
    const budget = signatureBudget(head.claimGasLimit, head.claimGasSetup, signatures);
    if (budget === null) throw new Error(limitDoesNotCover(signatures));
    return budget;
};

/** The header of a HASH-MODE transaction with that many signatures, signed now for `head` and sent at once. */
export const hashTapos = (head: SigningHead, signatures: number): Tapos => ({
    expiration: timeText(Number(head.headTime) + HASH_SIGN_AHEAD_SECONDS),
    flags: 0,
    refBlockIndex: head.refBlockIndex,
    claimBudget: budgetFor(head, signatures),
});

/**
 * The sequence to sign: max(the head's time in seconds, the last one
 * signed + 1). A `last` the chain could not hold (more than
 * MAX_SEQUENCE_AHEAD above the head: another chain's) is not believed.
 */
export const nextSequence = (headSeconds: number, last?: number): number => {
    const fromHead = Math.max(1, headSeconds);
    return last !== undefined && last <= headSeconds + MAX_SEQUENCE_AHEAD ? Math.max(fromHead, last + 1) : fromHead;
};

/**
 * The last sequence signed for each account. This one is the PAGE's: it
 * lives as long as the page does and is per account. (The supervisor's
 * plugins, which sign every app's transactions, keep theirs in the
 * supervisor's storage; this is for a page that signs by itself.)
 */
export type SequenceMemory = Map<string, number>;
const pageMemory: SequenceMemory = new Map();

/**
 * The header of a SEQUENCED transaction of `account`, the sender of its first action, with that many signatures,
 * for `head`; the memory is advanced. (The budget is stated first: a header that cannot be made uses no sequence.)
 */
export const sequencedTapos = (head: SigningHead, account: string, signatures: number, memory: SequenceMemory = pageMemory): Tapos & { sequence: number } => {
    const claimBudget = budgetFor(head, signatures);
    const sequence = nextSequence(Number(head.headTime), memory.get(account));
    memory.set(account, sequence);
    return {
        expiration: timeText(sequence),
        flags: SEQUENCED_FLAG,
        refBlockIndex: head.refBlockIndex,
        claimBudget,
        sequence,
    };
};

/** The chain's last sequence of `account` was read (after a refusal): the next one signed is above it. */
export const raiseSequence = (account: string, chainLast: number, memory: SequenceMemory = pageMemory): void => {
    if (chainLast > (memory.get(account) ?? 0)) memory.set(account, chainLast);
};

/**
 * Whether the node's words say that a sequenced transaction's sequence is
 * not above its account's last: this one or another of the account was
 * applied. A signer does NOT sign again on this alone: it first makes sure
 * its own transaction was not applied.
 */
export const isSequenceRefusal = (text: string): boolean =>
    text.includes("is not above the last of ") ||
    text.includes("or another of its account with the same sequence, was applied") ||
    text.includes("A later transaction of this account was applied");

/** What a person is told when a transaction of theirs lost its sequence to one signed on another device. */
export const signedElsewhereText = (account: string): string => `Another transaction of ${account} was signed elsewhere a moment ago: try again.`;
