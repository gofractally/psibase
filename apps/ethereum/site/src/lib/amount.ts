// AN AMOUNT OF ETH'S TOKEN, as a person reads it where the bridge's terms
// say one (its fee to move out): one unit is 10 gwei, so it is a decimal of
// ETH with eight places, the trailing zeros left off. And the ETH a call
// sends, which the plugin says in wei. (What a person TYPES, and an amount
// of any coin of the bridge's where it is listed, is coin-amount.ts's:
// each coin has its own places.)

const ONE = 100_000_000n;
const PLACES = 8;

/** Units as a decimal of eight places with the trailing zeros trimmed: 999000 is "0.00999", 100000000 is "1". */
export const amountText = (units: bigint): string => {
    const fraction = (units % ONE).toString().padStart(PLACES, "0").replace(/0+$/, "");
    return fraction ? `${units / ONE}.${fraction}` : `${units / ONE}`;
};

/** Wei (digits, as the plugin says the value of a call) as a decimal of ETH with the trailing zeros trimmed. */
export const etherText = (wei: string): string => {
    if (!/^[0-9]+$/.test(wei)) return wei;
    const padded = wei.padStart(19, "0");
    const fraction = padded.slice(-18).replace(/0+$/, "");
    const whole = BigInt(padded.slice(0, -18)).toString();
    return fraction ? `${whole}.${fraction}` : whole;
};
