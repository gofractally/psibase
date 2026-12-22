// AN AMOUNT OF THE BRIDGE'S TOKEN, as a person reads it and types it. One
// unit is 10 gwei, so an amount is a decimal of ETH with eight places.
//
// The intents take units (`withdraw(address, amount)`, `deposit_call(amount)`:
// ../../../client-plugin/api/src/lib.rs), so what a person typed is read
// here, by the rule of that file's `units`, and refused in its words; and
// units are written by the rule of its `eth`, with the trailing zeros and
// the unit's name left off (the token is shown by its own name beside the
// figure). amount.test.ts holds both to that file's own cases.

const ONE = 100_000_000n;
const PLACES = 8;
/** The most the token holds (a 64-bit number of units). */
const MOST = (1n << 64n) - 1n;

/** Units as a decimal of eight places with the trailing zeros trimmed: 999000 is "0.00999", 100000000 is "1". */
export const amountText = (units: bigint): string => {
    const fraction = (units % ONE).toString().padStart(PLACES, "0").replace(/0+$/, "");
    return fraction ? `${units / ONE}.${fraction}` : `${units / ONE}`;
};

const NOT_A_NUMBER = "an amount is a number of ETH, like 0.1";
const TOO_FINE = "an amount has at most eight decimal places (one unit is 10 gwei)";
const TOO_MUCH = "that is more than the bridge's token can hold";
const NOTHING = "an amount is more than nothing";

/** What a person typed, read: its units, or why it is not an amount. */
export type Typed = { units: bigint; refusal?: undefined } | { units?: undefined; refusal: string };

const digits = (text: string) => /^[0-9]*$/.test(text);

/** A decimal a person typed, in units: at most eight places, more than nothing, within what the token holds. */
export const unitsOf = (typed: string): Typed => {
    let text = typed.trim();
    if (text.endsWith("ETH") || text.endsWith("eth")) text = text.slice(0, -3).trim();
    const dot = text.indexOf(".");
    const whole = dot < 0 ? text : text.slice(0, dot);
    const fraction = dot < 0 ? "" : text.slice(dot + 1);
    if (whole === "" || !digits(whole) || !digits(fraction) || (dot >= 0 && fraction === "")) return { refusal: NOT_A_NUMBER };
    if (fraction.length > PLACES) return { refusal: TOO_FINE };
    const units = BigInt(whole) * ONE + BigInt(fraction.padEnd(PLACES, "0"));
    if (units > MOST) return { refusal: TOO_MUCH };
    if (units === 0n) return { refusal: NOTHING };
    return { units };
};

/** Wei (digits, as the plugin says the value of a call) as a decimal of ETH with the trailing zeros trimmed. */
export const etherText = (wei: string): string => {
    if (!/^[0-9]+$/.test(wei)) return wei;
    const padded = wei.padStart(19, "0");
    const fraction = padded.slice(-18).replace(/0+$/, "");
    const whole = BigInt(padded.slice(0, -18)).toString();
    return fraction ? `${whole}.${fraction}` : whole;
};
