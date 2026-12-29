import type { Work } from "@/lib/plugin";
import { MAX_BATCH, SPIN_MS, type Winner } from "./spin";
import { rewardUnits } from "./payline";

// expires_at is the hard cutoff for both winner selection and credit.
export const SEND_EARLY_MS = 5_000;
export const MIN_WINDOW_MS = 400;

export type Batch = {
    work: Work;
    winners: Winner[];
    units: number;
    retry?: boolean;
};

export function expiry(work: Work) {
    const end = Number(work.expires_at) * 1000;
    if (!Number.isSafeInteger(end) || end <= 0) throw new Error("Invalid ticket expiration.");
    return end;
}

export const sendAt = (work: Work) => expiry(work) - SEND_EARLY_MS;
export const deadline = (work: Work, now: number) => Math.min(now + SPIN_MS, sendAt(work));

export function totalUnits(winners: Winner[], difficulty: number) {
    return winners.reduce((sum, item) => {
        const units = rewardUnits(item.digest, difficulty);
        if (!units) throw new Error("Work below this ticket's target.");
        return sum + units;
    }, 0);
}

// The nonce is part of the transcript. A repeat across separate spins
// on one ticket is only one proof. Sort as u64, not lexicographic text.
export function combine(batch: Batch | null, work: Work, add: Winner[]): Batch {
    if (batch && (batch.work.ticket !== work.ticket || batch.work.account !== work.account))
        throw new Error("The work ticket changed before submission.");
    const items = new Map<bigint, Winner>();
    for (const winner of [...(batch?.winners ?? []), ...add]) {
        const nonce = BigInt(winner.nonce);
        if (nonce < 0n || nonce >= 1n << 64n || !/^[a-f0-9]{64}$/.test(winner.digest))
            throw new Error("Invalid nonce or digest.");
        const seen = items.get(nonce);
        if (seen && seen.digest !== winner.digest) throw new Error("Conflicting results for one nonce.");
        items.set(nonce, winner);
    }
    if (!items.size || items.size > MAX_BATCH) throw new Error("Invalid proof count.");
    const winners = [...items.entries()].sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0).map(([, winner]) => winner);
    return { work, winners, units: totalUnits(winners, work.difficulty) };
}

// All three inputs are in the same fixed-point share units. The result
// is the additional entitlement in ten-thousandths of a POW, pre-fees.
// Compute the exact difference before truncation, including self-dilution.
export function additionalPow(own: bigint, others: bigint, batch: bigint): bigint {
    const pool = 1_000_000n;
    const total = own + others;
    if (batch === 0n) return 0n;
    if (total === 0n) return pool;
    return pool * batch * others / (total * (total + batch));
}
