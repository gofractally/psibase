export const symbols = ["Seven", "Cherries", "Bell", "Clover", "Diamond", "Plum", "BAR", "Lemon", "Horseshoe"];

// Grouped numerical frequencies from the three-credit column on page one
// of https://easy.vegas/games/slots/par_sheets/Blazing7s.pdf.
// LuckyBlock assigns its own symbols to these local point awards.
export const SLOT_COUNT = 373_248;
export const payTable: { award: number; count: number; matches: 2 | 3; stops: number[] }[] = [
    { award: 5_000, count:      4, matches: 3, stops: [0] },
    { award: 1_000, count:     92, matches: 3, stops: [6] },
    { award:   600, count:     56, matches: 3, stops: [4] },
    { award:   400, count:     30, matches: 3, stops: [8] },
    { award:   300, count:    336, matches: 3, stops: [2] },
    { award:   200, count:  2_182, matches: 3, stops: [3] },
    { award:   120, count:     36, matches: 3, stops: [1] },
    { award:    80, count:    121, matches: 3, stops: [5] },
    { award:    60, count:    108, matches: 3, stops: [7] },
    { award:    40, count:  1_015, matches: 2, stops: [0] },
    { award:    20, count:  3_311, matches: 2, stops: [6] },
    { award:    10, count: 17_373, matches: 2, stops: [4, 8] },
    { award:     4, count:    812, matches: 2, stops: [2, 3] },
    { award:     2, count: 19_488, matches: 2, stops: [1, 5, 7] },
];

// There are 2^(256-difficulty) qualifying hashes. Count the digest's rank
// from one, so even a zero hash is defined. Truncate to hundredths of one
// percent before converting to Number: a miss can never round up to 100%.
const qualifying = (difficulty: number) => 1n << BigInt(256 - difficulty);
export function proofStrength(digest: string, difficulty: number) {
    const rank = BigInt("0x" + digest) + 1n;
    return Number(qualifying(difficulty) * 10_000n / rank) / 100;
}

// The chance that a spin of this many tries finds at least one win of a round.
export function jackpotChance(attempts: number, difficulty: number) {
    return -Math.expm1(attempts * Math.log1p(-(2 ** -difficulty)));
}

export function formatStrength(percent: number) {
    return percent.toFixed(2) + "%";
}

export const WEIGHT_SCALE = 10_000;
export const MAX_WEIGHT = 1_000;

// The weight the chain gives a win (the service's rule, `luckyblock_core::weight`): shown here, decided there.
export function rewardUnits(digest: string, difficulty: number) {
    const hash = BigInt("0x" + digest);
    const target = qualifying(difficulty);
    if (hash >= target) return 0;
    const units = target * BigInt(WEIGHT_SCALE) / (hash + 1n);
    return units >= BigInt(MAX_WEIGHT * WEIGHT_SCALE) ? MAX_WEIGHT * WEIGHT_SCALE : Number(units);
}

export function formatShares(units: string | number | bigint) {
    const value = BigInt(units);
    const fraction = (value % 10000n).toString().padStart(4, "0").replace(/0+$/, "");
    return (value / 10000n).toLocaleString() + (fraction ? "." + fraction : "");
}
