import { toHex } from "./bytes";
import { TICKET_BYTES } from "./engine";

export const SPIN_MS = 3_000;
export const SETTLE_MS = 1_300;
export const PRACTICE_BITS = 14;
/** The most wins one transaction carries (the service's `MAX_BATCH`; the plugin says it as `maxBatch`). */
export const MAX_BATCH = 16;
export const MAX_NONCE = (1n << 64n) - 1n;

/** What a spin's tries are made for. */
export type Work = {
    /** The round's window; 0: a local spin, of no round. */
    window: number;
    /** Whose tries they are; "Practice" for a local spin. */
    account: string;
    /** The round's seed, its difficulty and the account's number, as hex: 41 bytes. */
    ticket: string;
    /** The SHA-256 of the round's program as the chain says it, as hex; "" for a local spin. */
    program: string;
    difficulty: number;
    /** From when the round takes no more wins, in milliseconds since 1970. */
    closes: number;
};

export type Winner = { nonce: string; digest: string };

export type SpinResult = {
    reels: [number, number, number];
    award: number;
    slot: number;
    pointUnits: number;
    shareUnits: number;
    localOnly: boolean;
    work: Work;
    attempts: number;
    digest: string;
    bits: number;
    nonce: string;
    winners: Winner[];
};

export type WorkerRequest = {
    id: number;
    ticket: string;
    /** "": a local spin, whose program is run as made. */
    program: string;
    /** The first nonce to try, in digits. */
    first: string;
    practice: boolean;
    deadline: number;
    limit?: number;
};

export type Progress = {
    attempts: number;
    elapsedMs: number;
    digest: string;
    rewardUnits: number;
};
export type WorkerReply =
    | ({ kind: "progress"; id: number } & Progress)
    /** `next`: the first nonce the spin did not try, in digits. */
    | ({ kind: "complete"; id: number; bits: number; nonce: string; next: string; winners: Winner[] } & Progress)
    | { kind: "error"; id: number; message: string };

/** The ticket of `account` (as the number a try is made for) in a round. */
export function ticketOf(seed: Uint8Array, difficulty: number, account: bigint): string {
    const ticket = new Uint8Array(TICKET_BYTES);
    ticket.set(seed.subarray(0, 32));
    ticket[32] = difficulty;
    new DataView(ticket.buffer).setBigUint64(33, BigInt.asUintN(64, account), true);
    return toHex(ticket);
}

/** A spin of no round: a seed of this device's own, and nothing is sent. */
export function practiceWork(): Work {
    const seed = crypto.getRandomValues(new Uint8Array(32));
    return {
        window: 0,
        account: "Practice",
        ticket: ticketOf(seed, PRACTICE_BITS, 1n),
        program: "",
        difficulty: PRACTICE_BITS,
        closes: Date.now() + 30_000,
    };
}
