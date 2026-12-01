// Fee rates and transaction sizes. A rate is a bigint of satoshis per 1000
// virtual bytes, so "1.5 sat/vB" is exact and a fee is integer arithmetic.
import type { AccountType } from "./accounts";
import type { FeeEstimates } from "./esplora";

/** Satoshis per 1000 vB. */
export type FeeRate = bigint;

/** Nodes do not relay below 1 sat/vB. */
export const MIN_FEE_RATE: FeeRate = 1000n;
/** Far above any fee market there has been; a typo, not a choice. */
export const MAX_FEE_RATE: FeeRate = 5_000_000n;

/** The fee for a size at a rate, rounded up so the rate is never undershot. */
export const feeFor = (vsize: number, rate: FeeRate): bigint =>
    (BigInt(vsize) * rate + 999n) / 1000n;

/** "12.5" for 12500n. */
export const formatRate = (rate: FeeRate): string => {
    const frac = (rate % 1000n).toString().padStart(3, "0").replace(/0+$/, "");
    return `${rate / 1000n}${frac ? `.${frac}` : ""}`;
};

/** A sat/vB figure a person typed ("12", "1.5"); null when it is not one. */
export const parseRate = (text: string): FeeRate | null => {
    const t = text.trim();
    if (!/^(\d+\.?\d{0,3}|\.\d{1,3})$/.test(t) || t.length > 12) return null;
    const [whole = "", frac = ""] = t.split(".");
    return BigInt(whole || "0") * 1000n + BigInt(frac.padEnd(3, "0"));
};

/** The actual rate a transaction pays, for display. */
export const rateOf = (fee: bigint, vsize: number): FeeRate =>
    vsize > 0 ? (fee * 1000n) / BigInt(vsize) : 0n;

export type FeeTierId = "fast" | "normal" | "economy";

export interface FeeTier {
    id: FeeTierId;
    label: string;
    /** The confirmation target, in blocks. */
    blocks: number;
    /** About how long that is, in words. */
    eta: string;
    rate: FeeRate;
}

const TIERS: Omit<FeeTier, "rate">[] = [
    { id: "fast", label: "Fast", blocks: 1, eta: "~10 minutes" },
    { id: "normal", label: "Normal", blocks: 3, eta: "~30 minutes" },
    { id: "economy", label: "Economy", blocks: 6, eta: "~1 hour or more" },
];

/**
 * Three choices from a server's estimates. The estimate for the nearest
 * target at or beyond the tier's is used; a slower tier never costs more
 * than a faster one, and none goes below the relay floor.
 */
export const feeTiers = (estimates: FeeEstimates): FeeTier[] => {
    const targets = Object.entries(estimates)
        .map(([k, v]) => [Number(k), v] as const)
        .filter(([k, v]) => Number.isInteger(k) && k > 0 && Number.isFinite(v))
        .sort((a, b) => a[0] - b[0]);
    const at = (blocks: number): FeeRate => {
        const hit =
            targets.find(([k]) => k >= blocks) ?? targets[targets.length - 1];
        // The one place a float is read: a rate estimate, not an amount.
        const rate = hit ? BigInt(Math.ceil(hit[1] * 1000)) : MIN_FEE_RATE;
        return rate < MIN_FEE_RATE
            ? MIN_FEE_RATE
            : rate > MAX_FEE_RATE
              ? MAX_FEE_RATE
              : rate;
    };
    let ceiling: FeeRate | null = null;
    return TIERS.map((t) => {
        let rate = at(t.blocks);
        if (ceiling !== null && rate > ceiling) rate = ceiling;
        ceiling = rate;
        return { ...t, rate };
    });
};

// ---- Sizes, in weight units (4 per non-witness byte, 1 per witness byte) ----

/** version, locktime, the two counts; plus the segwit marker and flag. */
const OVERHEAD_WEIGHT = (4 + 4 + 1 + 1) * 4 + 2;
/** outpoint 36, empty scriptSig 1, sequence 4. */
const INPUT_BASE_WEIGHT = 41 * 4;

/**
 * A signed input's weight. P2WPKH's witness is a count, a signature of up to
 * 72 bytes with its sighash byte, and a 33-byte key; P2TR's is a count and a
 * 64-byte signature.
 */
export const inputWeight = (type: AccountType): number =>
    type === "segwit"
        ? INPUT_BASE_WEIGHT + 1 + (1 + 72) + (1 + 33)
        : INPUT_BASE_WEIGHT + 1 + (1 + 64);

/** value 8, script length 1, the script. */
export const outputWeight = (scriptLength: number): number =>
    (8 + 1 + scriptLength) * 4;

const count = (n: number) => (n < 0xfd ? 0 : 2 * 4);

/** The virtual size a transaction will have once signed (an upper bound). */
export const estimateVsize = (
    inputs: AccountType[],
    outputScriptLengths: number[],
): number => {
    const weight =
        OVERHEAD_WEIGHT +
        count(inputs.length) +
        count(outputScriptLengths.length) +
        inputs.reduce((w, t) => w + inputWeight(t), 0) +
        outputScriptLengths.reduce((w, l) => w + outputWeight(l), 0);
    return Math.ceil(weight / 4);
};
