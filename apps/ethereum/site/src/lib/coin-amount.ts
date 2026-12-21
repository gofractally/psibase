// AN AMOUNT OF A COIN ON ETHEREUM, as a person reads it and types it.
//
// The plugin says and takes an amount as the whole number of the coin's
// smallest part it is: 256 bits, exact (in an answer 32 bytes with the big
// end first; in a call and in what a call answers, hex). It never writes a
// decimal. How many decimal places a coin has is what its contract said
// (`decimals`; ETH has 18; none said: the amount is the whole number).
// THE PAGE ALONE WRITES THE DECIMAL, HERE, IN ONE FUNCTION (`coinText`),
// and reads what a person typed back into the whole number (`coinUnits`).
// coin-amount.test.ts holds both for 0 to 77 places.

/** The most Ethereum counts: 256 bits. */
export const MOST = (1n << 256n) - 1n;
/** The most decimal places an amount of 256 bits can have and still show a digit before the point. */
export const MOST_PLACES = 77;

/** The number in an answer's bytes (the big end first). */
export const unitsOfBytes = (bytes: Uint8Array): bigint => {
    let units = 0n;
    for (const byte of bytes) units = (units << 8n) | BigInt(byte);
    return units;
};

/** The number in what a call answers for bytes: hex of either case. What is not hex is nothing. */
export const unitsOfHex = (hex: unknown): bigint => (typeof hex === "string" && /^[0-9a-fA-F]+$/.test(hex) ? BigInt(`0x${hex}`) : 0n);

/** A number as a call takes an amount: 32 bytes, the big end first, as 64 hex digits. */
export const hexOfUnits = (units: bigint): string => units.toString(16).padStart(64, "0");

/**
 * THE ONE PLACE AN AMOUNT OF A COIN IS WRITTEN: `units` of the coin's
 * smallest part as a decimal with `places` places, the trailing zeros and
 * a bare point left off. No places (null, or 0): the whole number.
 * 1500000 with 6 is "1.5"; 1 with 18 is "0.000000000000000001".
 */
export const coinText = (units: bigint, places: number | null): string => {
    const digits = units.toString();
    if (!places || places < 0) return digits;
    const padded = digits.padStart(places + 1, "0");
    const fraction = padded.slice(-places).replace(/0+$/, "");
    const whole = padded.slice(0, -places);
    return fraction ? `${whole}.${fraction}` : whole;
};

/** What a person typed, read: the whole number of the coin's smallest part, or why it is not an amount of this coin. */
export type TypedCoin = { units: bigint; refusal?: undefined } | { units?: undefined; refusal: string };

const NOT_A_NUMBER = "an amount is a number, like 0.1";
const WHOLE_ONLY = "this coin has no decimal places: an amount of it is a whole number";
const TOO_MUCH = "that is more than Ethereum can count";
const tooFine = (places: number) => `this coin has at most ${places} decimal ${places === 1 ? "place" : "places"}`;

/** The most the bridge holds of a coin: a 64-bit number of its units. */
const MOST_UNITS = (1n << 64n) - 1n;
const NOTHING = "an amount is more than nothing";
const TOO_MUCH_HERE = "that is more than the bridge's token can hold";

/**
 * A decimal a person typed, as units OF A COIN OF THE BRIDGE'S, which has
 * `places` places here (ETH: 8; another coin: its own): the intents take
 * units (`withdraw`, `deposit_call`, `approve_call`), more than nothing
 * and within what a token holds.
 */
export const bridgeUnits = (typed: string, places: number): TypedCoin => {
    const read = coinUnits(typed, places);
    if (read.units === undefined) return read;
    if (read.units > MOST_UNITS) return { refusal: TOO_MUCH_HERE };
    return read.units === 0n ? { refusal: NOTHING } : read;
};

/** A decimal a person typed, as the whole number of a coin with `places` places. Whether it is too much, or nothing, is the plugin's to say. */
export const coinUnits = (typed: string, places: number | null): TypedCoin => {
    const text = typed.trim();
    const dot = text.indexOf(".");
    const whole = dot < 0 ? text : text.slice(0, dot);
    const fraction = dot < 0 ? "" : text.slice(dot + 1);
    if (whole === "" || !/^[0-9]+$/.test(whole) || !/^[0-9]*$/.test(fraction) || (dot >= 0 && fraction === "")) return { refusal: NOT_A_NUMBER };
    const most = places ?? 0;
    if (fraction.length > most) return { refusal: most === 0 ? WHOLE_ONLY : tooFine(most) };
    const units = BigInt(whole + fraction.padEnd(most, "0"));
    return units > MOST ? { refusal: TOO_MUCH } : { units };
};
