// Amounts are whole satoshis in a bigint from the moment they are read to the
// moment they are shown. Nothing here goes through a floating point number.

export const SATS_PER_BTC = 100_000_000n;
/** No amount can exceed the 21 million coin supply. */
export const MAX_SATS = 21_000_000n * SATS_PER_BTC;

const group = (digits: string) => digits.replace(/\B(?=(\d{3})+(?!\d))/g, ",");

/**
 * Satoshis as a BTC figure: "0.00012345". Trailing zeros are dropped unless
 * `fixed`, which keeps all eight decimals so figures line up in a column.
 */
export const formatBtc = (sats: bigint, opts: { fixed?: boolean } = {}) => {
    const neg = sats < 0n;
    const abs = neg ? -sats : sats;
    const whole = group((abs / SATS_PER_BTC).toString());
    let frac = (abs % SATS_PER_BTC).toString().padStart(8, "0");
    if (!opts.fixed) frac = frac.replace(/0+$/, "");
    return `${neg ? "-" : ""}${whole}${frac ? `.${frac}` : ""}`;
};

/** Satoshis with thousands separators: "12,345". */
export const formatSats = (sats: bigint) =>
    `${sats < 0n ? "-" : ""}${group((sats < 0n ? -sats : sats).toString())}`;

export class AmountError extends Error {}

const checkRange = (sats: bigint) => {
    if (sats > MAX_SATS)
        throw new AmountError("That is more bitcoin than will ever exist.");
    return sats;
};

/**
 * A BTC figure a person typed, as satoshis. Accepts "1", "0.5", ".5", "1."
 * and thousands separators; rejects signs, exponents and a ninth decimal.
 */
export const parseBtc = (text: string): bigint => {
    const t = text.trim().replace(/,/g, "");
    if (!/^(\d+\.?\d*|\.\d+)$/.test(t))
        throw new AmountError("Enter an amount, like 0.001.");
    const [whole = "", frac = ""] = t.split(".");
    if (frac.length > 8)
        throw new AmountError("Bitcoin has at most 8 decimal places.");
    if (whole.length > 9) checkRange(MAX_SATS + 1n);
    return checkRange(
        BigInt(whole || "0") * SATS_PER_BTC + BigInt(frac.padEnd(8, "0")),
    );
};

/** A whole number of satoshis a person typed. */
export const parseSats = (text: string): bigint => {
    const t = text.trim().replace(/,/g, "");
    if (!/^\d+$/.test(t))
        throw new AmountError("Enter a whole number of sats.");
    if (t.length > 17) checkRange(MAX_SATS + 1n);
    return checkRange(BigInt(t));
};

/** The start and end of an address or txid, for a line of a list. */
export const shorten = (text: string, head = 8, tail = 6) =>
    text.length <= head + tail + 1
        ? text
        : `${text.slice(0, head)}…${text.slice(-tail)}`;

/** An address in groups of four characters, which is how it is read aloud. */
export const groupAddress = (address: string): string[] =>
    address.match(/.{1,4}/g) ?? [];
