/**
 * A decimal amount ("100", "2.5") in the token's smallest units, for a
 * token of `precision` decimal places. Refuses what is not an amount, and
 * more places than the token has (nothing is rounded away).
 */
export const amountUnits = (decimal: string, precision: number): bigint => {
    const text = decimal.trim();
    const match = /^(\d+)(?:\.(\d+))?$/.exec(text);
    if (!match) throw new Error(`"${decimal}" is not an amount: digits, with a decimal point if needed.`);
    const places = match[2] ?? "";
    if (places.length > precision)
        throw new Error(`"${decimal}" has more decimal places than the token has (${precision}).`);
    const units = BigInt(match[1] + places.padEnd(precision, "0"));
    if (units > 0xffffffffffffffffn) throw new Error(`"${decimal}" is more than a token can hold.`);
    return units;
};
