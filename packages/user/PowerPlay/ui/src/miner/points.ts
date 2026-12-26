import { payTable, SLOT_COUNT, symbols, WEIGHT_SCALE } from "./payline";
import type { SpinResult } from "./spin";

type Reels = SpinResult["reels"];

// Each of the 9³ possible pictures belongs to exactly one award. A pair
// in any position pays for its repeated symbol. Misses have no pair.
const tiers = payTable.map(row => ({ ...row, variants: [] as Reels[] }));
const misses: Reels[] = [];
for (let a = 0; a < symbols.length; ++a) {
    for (let b = 0; b < symbols.length; ++b) {
        for (let c = 0; c < symbols.length; ++c) {
            const repeated = a === b || a === c ? a : b === c ? b : -1;
            if (repeated < 0) {
                misses.push([a, b, c]);
                continue;
            }
            const matches = a === b && b === c ? 3 : 2;
            const tier = tiers.find(t => t.matches === matches && t.stops.includes(repeated));
            if (!tier) throw new Error("Missing PowerPlay award for matching symbols.");
            tier.variants.push([a, b, c]);
        }
    }
}

/** A picture's match as the pay table writes it ("2 × Cherries", "3 × Bell"); empty where no symbol repeats. */
export function matchName([a, b, c]: Reels) {
    const repeated = a === b || a === c ? a : b === c ? b : -1;
    return repeated < 0 ? "" : `${a === b && b === c ? 3 : 2} × ${symbols[repeated]}`;
}

export function slotResult(slot: number, selector = 0n) {
    if (!Number.isInteger(slot) || slot < 0 || slot >= SLOT_COUNT) throw new Error("Invalid slot index.");
    let award = 0;
    let variants = misses;
    for (const tier of tiers) {
        if (slot < tier.count) {
            award = tier.award;
            variants = tier.variants;
            break;
        }
        slot -= tier.count;
    }
    return { award, reels: variants[Number(selector % BigInt(variants.length))] };
}

/** The outcomes that pay: the first slots of the table, the best award first. */
export const PAYING = payTable.reduce((sum, tier) => sum + tier.count, 0);

/**
 * What a spin's best try lands on the reels and pays in points.
 *
 * `difficulty` is given for a spin that found a proof (the best try of such a spin is its best
 * proof). A PROOF ALWAYS LANDS A MATCH, and a better one the further it is past the round's target: what
 * the machine says it found and what the reels show are one thing. Its place among the paying outcomes is its
 * place under the target (the target itself the lowest pair; the top award for a find 11,241 times past it),
 * unless the spin's own rank is better still.
 */
export function localPayline(digest: string, attempts: number, difficulty?: number) {
    if (!Number.isSafeInteger(attempts) || attempts < 1) throw new Error("A spin needs at least one attempt.");
    const hash = BigInt("0x" + digest);
    // For a single attempt p is the chance of reaching this hash or lower.
    // For the best of n, q = 1 - (1-p)^n. This normalizes spins of different
    // lengths. log1p and expm1 keep small probabilities accurate.
    const p = Number(hash + 1n) / 2 ** 256;
    const q = -Math.expm1(attempts * Math.log1p(-p));
    let slot = Math.min(SLOT_COUNT - 1, Math.floor(q * SLOT_COUNT));
    if (difficulty !== undefined) {
        const target = 1n << BigInt(256 - difficulty);
        if (hash < target) slot = Math.min(slot, Number((hash * BigInt(PAYING)) / target));
    }
    const { award, reels } = slotResult(slot, hash & ((1n << 128n) - 1n));
    const pointUnits = attempts * award * (WEIGHT_SCALE / 1_000);
    return { award, reels, pointUnits, slot, percentile: 100 * (1 - q) };
}
