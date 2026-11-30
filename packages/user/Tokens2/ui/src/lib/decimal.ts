// Amounts are decimal strings; a token's amount is a u64 of its smallest
// unit. These helpers are for the convenience of the forms only: the
// plugin checks every amount for real.

const MAX_UNITS = (1n << 64n) - 1n;

export const MAX_PRECISION = 18;
export const MAX_MEMO_BYTES = 80;
export const MAX_ICON_BYTES = 32 * 1024;

/**
 * What a person typed, as a count of the token's smallest unit; `null` if
 * it is not an amount this token can hold (not a number, negative, more
 * decimal places than the token has, or too large).
 */
export function toUnits(input: string, precision: number): bigint | null {
    const text = input.trim().replace(/,/g, "");
    const match = /^(\d*)(?:\.(\d*))?$/.exec(text);
    if (!match) return null;
    const whole = match[1];
    const frac = match[2] ?? "";
    if (whole === "" && frac === "") return null;
    if (frac.length > precision) return null;
    const units = BigInt((whole || "0") + frac.padEnd(precision, "0"));
    return units > MAX_UNITS ? null : units;
}

/** A count of smallest units as a decimal with exactly `precision` places. */
export function fromUnits(units: bigint, precision: number): string {
    const digits = units.toString().padStart(precision + 1, "0");
    if (precision === 0) return digits;
    return `${digits.slice(0, -precision)}.${digits.slice(-precision)}`;
}

/** What a person typed, as the plugin expects it; `null` if not an amount. */
export function normalizeAmount(
    input: string,
    precision: number,
): string | null {
    const units = toUnits(input, precision);
    return units === null ? null : fromUnits(units, precision);
}

/** The sum of decimal amounts of one token, written as that token writes it. */
export function sumAmounts(amounts: string[], precision: number): string {
    return fromUnits(
        amounts.reduce((total, a) => total + (toUnits(a, precision) ?? 0n), 0n),
        precision,
    );
}

/** Whether a decimal string is zero ("0", "0.000"). */
export function isZero(amount: string): boolean {
    return !/[1-9]/.test(amount);
}

/** A decimal string with the whole part grouped in thousands. */
export function formatAmount(amount: string): string {
    const [whole, frac] = amount.split(".");
    const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
    return frac === undefined ? grouped : `${grouped}.${frac}`;
}

/** How an amount of a token with this many decimal places looks. */
export function exampleAmount(precision: number): string {
    const frac = "5".padEnd(precision, "0").slice(0, precision);
    return formatAmount(precision === 0 ? "1250" : `1250.${frac}`);
}

/** The largest amount a token with this many decimal places can have. */
export function largestAmount(precision: number): string {
    return fromUnits(MAX_UNITS, precision);
}

/** The length of a text as the chain counts it: bytes of UTF-8. */
export function byteLength(text: string): number {
    return new TextEncoder().encode(text).length;
}

/** A size in bytes, for a person. */
export function formatBytes(bytes: number): string {
    return bytes < 1024 ? `${bytes} bytes` : `${(bytes / 1024).toFixed(1)} KiB`;
}
