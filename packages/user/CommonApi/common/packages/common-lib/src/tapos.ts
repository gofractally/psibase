// A TRANSACTION'S HEADER, as a signer in a page builds it
// (gofractally/psibase#2512). This module imports nothing: a page that
// wants only this takes this file.
//
// The node's `/common/tapos/head` gives the head block as a signer needs
// it, all four members of ONE block:
//
//     {"refBlockIndex":7,"refBlockSuffix":3141592653,"blockNum":135,"time":"2027-01-15T08:00:00Z"}
//
// A header is counted from that block's TIME, never from this computer's
// clock, in one of two modes, which the signer chooses per transaction:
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

/** What `/common/tapos/head` answers. */
export type HeadTapos = {
    refBlockIndex: number;
    refBlockSuffix: number;
    /** The head block's number */
    blockNum: number;
    /** The head block's time, as its header has it: "2027-01-15T08:00:00Z" (whole seconds) */
    time: string;
};

/** A transaction's header, as `/common/pack/Transaction` reads it. */
export type Tapos = {
    refBlockIndex: number;
    refBlockSuffix: number;
    flags: number;
    /** A time; of a sequenced transaction, its sequence written as the time that many seconds after 1970. */
    expiration: string;
};

/** The flag of a transaction that is never sent to the chain (a login). */
export const DO_NOT_BROADCAST_FLAG = 1 << 0;
/** The flag of a sequenced transaction. */
export const SEQUENCED_FLAG = 1 << 1;
/** A hash-mode transaction expires this long after the head block's time. */
export const HASH_SIGN_AHEAD_SECONDS = 8;
/** A sequence may be at most this far above the block's time in seconds. */
export const MAX_SEQUENCE_AHEAD = 3600;

const NO_HEAD = "the network did not say where its chain is";

/** A block's time as text, in whole seconds since 1970 (rounded down); NaN if it is not one. */
export const secondsOf = (time: string): number => {
    // (The fraction has as many digits as the time's unit: read here, not left to the browser's reading of a date.)
    const m = /^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})(?:\.\d+)?Z$/.exec(time);
    return m ? Math.floor(Date.parse(`${m[1]}Z`) / 1000) : NaN;
};

/** `seconds` since 1970 as a header's `expiration` is written. */
export const timeText = (seconds: number): string => new Date(seconds * 1000).toISOString().replace(/\.\d+Z$/, "Z");

/** The head, if `said` is the answer of `/common/tapos/head`; throws otherwise: there is no other source of the chain's time. */
export const readHead = (said: unknown): HeadTapos => {
    const { refBlockIndex, refBlockSuffix, blockNum, time } = (said ?? {}) as Record<string, unknown>;
    if (
        typeof refBlockIndex !== "number" ||
        typeof refBlockSuffix !== "number" ||
        typeof blockNum !== "number" ||
        typeof time !== "string" ||
        !Number.isFinite(secondsOf(time))
    )
        throw new Error(NO_HEAD);
    return { refBlockIndex, refBlockSuffix, blockNum, time };
};

/** Asks the node at `baseUrl` (this page's host if empty) for its head. Never answered from a cache. */
export const fetchHead = async (baseUrl = ""): Promise<HeadTapos> => {
    const reply = await fetch(baseUrl.replace(/\/+$/, "") + "/common/tapos/head", { cache: "no-store" });
    if (!reply.ok) throw new Error(`${NO_HEAD} (${reply.status})`);
    return readHead(await reply.json().catch(() => undefined));
};

/** The header of a HASH-MODE transaction signed now, to be sent at once. */
export const hashTapos = (head: HeadTapos): Tapos => ({
    refBlockIndex: head.refBlockIndex,
    refBlockSuffix: head.refBlockSuffix,
    flags: 0,
    expiration: timeText(secondsOf(head.time) + HASH_SIGN_AHEAD_SECONDS),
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

/** The header of a SEQUENCED transaction of `account`, the sender of its first action; the memory is advanced. */
export const sequencedTapos = (head: HeadTapos, account: string, memory: SequenceMemory = pageMemory): Tapos & { sequence: number } => {
    const sequence = nextSequence(secondsOf(head.time), memory.get(account));
    memory.set(account, sequence);
    return {
        refBlockIndex: head.refBlockIndex,
        refBlockSuffix: head.refBlockSuffix,
        flags: SEQUENCED_FLAG,
        expiration: timeText(sequence),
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
