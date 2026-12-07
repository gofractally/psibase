// Amounts are decimal strings; a token's amount is a u64 of its smallest
// unit. These helpers are for the convenience of the forms only: the
// plugin checks every amount for real.

const MAX_UNITS = (1n << 64n) - 1n;

export const MAX_PRECISION = 8;
export const MAX_MEMO_BYTES = 80;
export const MAX_ICON_BYTES = 32 * 1024;

/**
 * What a person typed, without the commas that group the whole part in
 * threes ("1,000.5" is 1000.5); `null` if a comma stands anywhere else. A
 * comma is never taken out blindly and never read as a decimal point:
 * "1,5", from a keyboard that writes decimals with a comma, is refused,
 * not taken for 15.
 */
function ungrouped(input: string): string | null {
    const text = input.trim();
    if (!text.includes(",")) return text;
    const point = text.indexOf(".");
    const whole = point < 0 ? text : text.slice(0, point);
    const rest = point < 0 ? "" : text.slice(point);
    if (rest.includes(",") || !/^\d{1,3}(,\d{3})+$/.test(whole)) return null;
    return whole.replace(/,/g, "") + rest;
}

/** What to tell a person whose amount has a comma that groups nothing. */
export function commaHint(input: string): string | null {
    return input.includes(",") && ungrouped(input) === null
        ? "A comma only groups thousands here: write 1,000.5 or 1000.5."
        : null;
}

/**
 * What to tell a person whose amount is not one the token can hold.
 * Without `precision` the token's decimal places are not known here.
 */
export function notAnAmount(input: string, precision?: number): string {
    const comma = commaHint(input);
    if (comma) return comma;
    if (precision === undefined) return "Enter a number.";
    return precision === 0
        ? "Enter a whole number."
        : `Enter a number with at most ${precision} decimal places.`;
}

/**
 * What a person typed, as a count of the token's smallest unit; `null` if
 * it is not an amount this token can hold (not a number, negative, more
 * decimal places than the token has, or too large).
 */
export function toUnits(input: string, precision: number): bigint | null {
    const text = ungrouped(input);
    if (text === null) return null;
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

/**
 * What a person typed, as a decimal, for a token whose decimal places are
 * not known here (the payer's wallet checks it against the token); `null`
 * if it is not a number. The zero that may be left out before the point is
 * put in, and a point with nothing after it is dropped.
 */
export function plainAmount(input: string): string | null {
    const text = ungrouped(input);
    if (text === null) return null;
    const match = /^(\d{0,20})(?:\.(\d{0,18}))?$/.exec(text);
    if (!match) return null;
    const frac = match[2] ?? "";
    if (match[1] === "" && frac === "") return null;
    return `${match[1] || "0"}${frac === "" ? "" : `.${frac}`}`;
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
