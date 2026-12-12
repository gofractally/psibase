// The page's figures as words: a rate, a wait, an amount.

/** Hashes a second: "1.2 million", "950 thousand". */
export const rateWords = (perSecond: number): string => {
    if (!(perSecond > 0)) return "0";
    const units: [number, string][] = [
        [1e12, "trillion"],
        [1e9, "billion"],
        [1e6, "million"],
        [1e3, "thousand"],
    ];
    for (const [size, name] of units) {
        if (perSecond >= size) return `${(perSecond / size).toFixed(perSecond >= 10 * size ? 0 : 1)} ${name}`;
    }
    return perSecond.toFixed(0);
};

/**
 * How long a proof is expected to take: said plainly, whatever it is.
 * "about 40 seconds", "about 3 hours", "about 12 years", "longer than a thousand years".
 */
export const waitWords = (seconds: number): string => {
    if (!Number.isFinite(seconds) || seconds <= 0) return "not known yet";
    const year = 365.25 * 86400;
    if (seconds > 1000 * year) return "longer than a thousand years";
    const units: [number, string][] = [
        [year, "year"],
        [30.44 * 86400, "month"],
        [86400, "day"],
        [3600, "hour"],
        [60, "minute"],
        [1, "second"],
    ];
    for (const [size, name] of units) {
        if (seconds >= size) {
            const n = Math.round(seconds / size);
            return `about ${n} ${name}${n === 1 ? "" : "s"}`;
        }
    }
    return "under a second";
};

/** An amount of a token's smallest units, with its point. */
export const amountWords = (units: bigint, precision: number): string => {
    const text = units.toString().padStart(precision + 1, "0");
    const whole = text.slice(0, text.length - precision);
    const part = precision ? text.slice(-precision).replace(/0+$/, "") : "";
    return part ? `${whole}.${part}` : whole;
};

/** A target or a hash, short: its first digits that say something. */
export const shortHex = (bytes: Uint8Array, digits = 12): string => {
    const text = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
    return `${text.slice(0, digits)}…`;
};
