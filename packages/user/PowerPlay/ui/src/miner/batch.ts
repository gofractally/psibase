import { rewardUnits } from "./payline";
import { MAX_BATCH, SPIN_MS, type Winner, type Work } from "./spin";

/** A round's wins are sent at least this long before it takes no more: a late transaction is refused whole. */
export const SEND_EARLY_MS = 20_000;
export const MIN_WINDOW_MS = 400;
/** Wins wait at most this long for more to share their transaction. */
export const BATCH_WAIT_MS = 60_000;

/** Wins of one round, found and not yet said by the chain to be taken. */
export type Batch = {
    work: Work;
    winners: Winner[];
    units: number;
    /** When its first win was found, in milliseconds since 1970. */
    since: number;
    /** It was sent and nothing came back: sent again only when the person says so. */
    retry?: boolean;
};

/** From when the work's round takes no more wins, in milliseconds since 1970. */
export function expiry(work: Work) {
    if (!Number.isSafeInteger(work.closes) || work.closes <= 0) throw new Error("Invalid round end.");
    return work.closes;
}

/** The latest a batch of the work's round is sent. */
export const sendAt = (work: Work) => expiry(work) - SEND_EARLY_MS;
export const deadline = (work: Work, now: number) => Math.min(now + SPIN_MS, sendAt(work));

/**
 * When a batch is sent by itself, by the device's clock: at once when it is full; else a minute after its
 * first win, or when its round is about to take no more, whichever is first. One that was sent and not
 * answered is never sent by itself again (`Infinity`): it waits for the person's word, or for the chain's
 * that its round is closed or that it has the wins (lib/waiting.ts). This says only WHEN to send: a
 * batch is never dropped because of the time here.
 */
export const dueAt = (batch: Batch) =>
    batch.retry ? Number.POSITIVE_INFINITY : batch.winners.length >= MAX_BATCH ? 0 : Math.min(batch.since + BATCH_WAIT_MS, sendAt(batch.work));

export function totalUnits(winners: Winner[], difficulty: number) {
    return winners.reduce((sum, item) => {
        const units = rewardUnits(item.digest, difficulty);
        if (!units) throw new Error("Work below this round's target.");
        return sum + units;
    }, 0);
}

// The nonce is part of what a try is. A repeat across separate spins on one ticket is one win. Sorted
// as 64-bit numbers, not as text: the chain takes an account's wins in a round by ascending nonce.
export function combine(batch: Batch | null, work: Work, add: Winner[], now: number): Batch {
    if (batch && (batch.work.ticket !== work.ticket || batch.work.account !== work.account || batch.work.window !== work.window))
        throw new Error("The round changed before the wins were sent.");
    const items = new Map<bigint, Winner>();
    for (const winner of [...(batch?.winners ?? []), ...add]) {
        if (!/^\d+$/.test(winner.nonce)) throw new Error("Invalid nonce or digest.");
        const nonce = BigInt(winner.nonce);
        if (nonce >= 1n << 64n || !/^[a-f0-9]{64}$/.test(winner.digest)) throw new Error("Invalid nonce or digest.");
        const seen = items.get(nonce);
        if (seen && seen.digest !== winner.digest) throw new Error("Conflicting results for one nonce.");
        items.set(nonce, winner);
    }
    if (!items.size || items.size > MAX_BATCH) throw new Error("Invalid win count.");
    const winners = [...items.entries()].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)).map(([, winner]) => winner);
    return { work, winners, units: totalUnits(winners, work.difficulty), since: batch?.since ?? now };
}

/**
 * Of a batch, the wins the chain can still take: those from the nonce `next` on, the least the account's
 * next win in the round may have (below it the chain has taken them, or takes them no more). Null: none.
 */
export function fromNonce(batch: Batch, next: bigint): Batch | null {
    const winners = batch.winners.filter((winner) => BigInt(winner.nonce) >= next);
    if (winners.length === batch.winners.length) return batch;
    if (!winners.length) return null;
    const rest = combine(null, batch.work, winners, batch.since);
    return batch.retry ? { ...rest, retry: true } : rest;
}
