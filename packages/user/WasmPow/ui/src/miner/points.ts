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
            if (!tier) throw new Error("Missing LuckyBlock award for matching symbols.");
            tier.variants.push([a, b, c]);
        }
    }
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

export function localPayline(digest: string, attempts: number) {
    if (!Number.isSafeInteger(attempts) || attempts < 1) throw new Error("A spin needs at least one attempt.");
    const hash = BigInt("0x" + digest);
    // For a single attempt p is the chance of reaching this hash or lower.
    // For the best of n, q = 1 - (1-p)^n. This normalizes spins of different
    // lengths. log1p and expm1 keep small probabilities accurate.
    const p = Number(hash + 1n) / 2 ** 256;
    const q = -Math.expm1(attempts * Math.log1p(-p));
    const slot = Math.min(SLOT_COUNT - 1, Math.floor(q * SLOT_COUNT));
    const { award, reels } = slotResult(slot, hash & ((1n << 128n) - 1n));
    const pointUnits = attempts * award * (WEIGHT_SCALE / 1_000);
    return { award, reels, pointUnits, slot, percentile: 100 * (1 - q) };
}
