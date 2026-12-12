// Amounts and prices, as the page writes and reads them. An amount is
// ATOMS (a token's smallest unit) as decimal digits; a price is the pair
// (m, x) of the service's grid: m * 2^x quote atoms for one base atom,
// 512 <= m <= 1023, -64 <= x <= 64. Nothing here rounds an amount.

export type Price = { m: number; x: number };

/** A price as one number that sorts by value (m is always 512..1023). */
export const priceKey = (m: number, x: number): number => (x + 64) * 1024 + m;

/** Atoms as words: "1,234.5" for 12345000 at precision 4. */
export const amountWords = (atoms: string, precision: number): string => {
    const digits = atoms.replace(/^0+(?=\d)/, "");
    const padded = digits.padStart(precision + 1, "0");
    const whole = padded.slice(0, padded.length - precision);
    const part = precision ? padded.slice(padded.length - precision).replace(/0+$/, "") : "";
    const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
    return part ? `${grouped}.${part}` : grouped;
};

/** Atoms as a person would type them: the same digits with no thousands separators (what "Max" puts in a field). */
export const amountTyped = (atoms: string, precision: number): string => amountWords(atoms, precision).replace(/,/g, "");

/**
 * What a person typed, as atoms; or why it is not an amount. Digits with
 * at most one point; commas only as thousands separators; never rounded.
 */
export const atomsOf = (typed: string, precision: number, what = "The amount"): { atoms: string } | { problem: string } => {
    const text = typed.trim();
    if (text === "") return { problem: `${what} is empty.` };
    if (!/^(\d{1,3}(,\d{3})+|\d*)(\.\d*)?$/.test(text) || text === ".") {
        return { problem: /,/.test(text) && /^[\d.,]+$/.test(text) ? `${what} has a comma that is not a thousands separator.` : `${what} must be a positive number.` };
    }
    const [whole, part = ""] = text.replace(/,/g, "").split(".");
    if (part.length > precision) return { problem: precision ? `${what} has at most ${precision} decimal places.` : `${what} is a whole number.` };
    const digits = ((whole || "0") + part.padEnd(precision, "0")).replace(/^0+(?=\d)/, "");
    if (digits === "0") return { problem: `${what} is zero.` };
    if (digits.length > 20 || BigInt(digits) > 18446744073709551615n) return { problem: `${what} is too large.` };
    return { atoms: digits };
};

/** A grid price in the tokens' own units (quote for one base), as a number for display. */
export const priceNumber = (m: number, x: number, basePrecision: number, quotePrecision: number): number => m * 2 ** x * 10 ** (basePrecision - quotePrecision);

/** Six significant digits, no exponent for ordinary sizes. */
export const priceWords = (value: number): string => {
    if (!Number.isFinite(value) || value <= 0) return "—";
    if (value >= 1e15 || value < 1e-9) return value.toExponential(4);
    const digits = Math.max(0, 5 - Math.floor(Math.log10(value)));
    return value.toLocaleString("en-US", { maximumFractionDigits: Math.min(digits, 12), minimumFractionDigits: 0 });
};

/**
 * The grid price nearest a typed one, never past it: a bid is rounded
 * DOWN (it never pays more than typed), an ask UP (it never sells for
 * less). Null: not on the grid's range.
 */
export const gridPrice = (typed: number, basePrecision: number, quotePrecision: number, up: boolean): Price | null => {
    const raw = typed * 10 ** (quotePrecision - basePrecision);
    if (!Number.isFinite(raw) || raw <= 0) return null;
    let x = Math.floor(Math.log2(raw)) - 9;
    let scaled = raw / 2 ** x;
    // (A rounding of the logarithm at a power of two.)
    if (scaled >= 1024) {
        x += 1;
        scaled /= 2;
    } else if (scaled < 512) {
        x -= 1;
        scaled *= 2;
    }
    let m = up ? Math.ceil(scaled - 1e-9) : Math.floor(scaled + 1e-9);
    if (m >= 1024) {
        m = 512;
        x += 1;
    }
    if (m < 512 || x < -64 || x > 64) return null;
    return { m, x };
};

/** ceil(d * m * 2^x) and floor of it: quote atoms for d base atoms at a price. */
export const quoteCeil = (d: bigint, p: Price): bigint => {
    const n = d * BigInt(p.m);
    if (p.x >= 0) return n << BigInt(p.x);
    const shift = BigInt(-p.x);
    return (n + (1n << shift) - 1n) >> shift;
};
export const quoteFloor = (d: bigint, p: Price): bigint => {
    const n = d * BigInt(p.m);
    return p.x >= 0 ? n << BigInt(p.x) : n >> BigInt(-p.x);
};
/** The most base atoms `r` quote atoms buy at a price: floor(r / (m * 2^x)). */
export const baseFor = (r: bigint, p: Price): bigint => (p.x >= 0 ? r / (BigInt(p.m) << BigInt(p.x)) : (r << BigInt(-p.x)) / BigInt(p.m));

export const ceilDiv = (a: bigint, b: bigint): bigint => (a + b - 1n) / b;
export const FEE_PPM = 1000n;
export const fee = (a: bigint): bigint => ceilDiv(a * FEE_PPM, 1000000n);

/** remaining = floor(s * R / S) and earned = floor(s * (acc - acc0) / 2^64), exactly. */
export const remainingOf = (s: bigint, r: bigint, shares: bigint): bigint => (shares === 0n ? 0n : (s * r) / shares);
export const earnedOf = (s: bigint, acc: bigint, acc0: bigint): bigint => (acc > acc0 ? (s * (acc - acc0)) >> 64n : 0n);
