// What the admin page says of the miner's pot (miner-pot.ts): figures as a person reads them.

export interface MinerPot {
    /** The token a window is paid in, and its name and decimal places. */
    token: number;
    tokenLabel: string;
    precision: number;
    /** What a window opened now pays, and what the service holds to pay from: the token's smallest units. */
    pot: bigint;
    holds: bigint;
}

/**
 * What the page asks the mining service's `rules` for, by the names the
 * service's answer has them (packages/user/Mining/query-service: `Rules`).
 * A name the service does not have fails the whole question, and the page
 * then draws no pot at all: the test holds these names to the service's
 * source.
 */
export const POT_FIELDS = ["token", "tokenLabel", "precision", "pot", "holds"] as const;
export const POT_ASK = `{ rules { ${POT_FIELDS.join(" ")} } }`;

/** `units` of a token of `precision` places as a person reads it: "1,000,000", "12.5". */
export const amountWords = (units: bigint, precision: number): string => {
    const scale = 10n ** BigInt(precision);
    const whole = (units / scale).toLocaleString("en-US");
    const part = (units % scale).toString().padStart(precision, "0").replace(/0+$/, "");
    return part ? `${whole}.${part}` : whole;
};

/** How many windows what the service holds pays in full. None where a window pays nothing. */
export const windowsPaid = (pot: MinerPot): bigint | undefined => (pot.pot > 0n ? pot.holds / pot.pot : undefined);

/** What the page says of the pot. */
export const potWords = (pot: MinerPot): string => {
    const name = pot.tokenLabel || "of the token";
    const holds = `The pot holds ${amountWords(pot.holds, pot.precision)} ${name}.`;
    const windows = windowsPaid(pot);
    if (windows === undefined) return `${holds} A window pays nothing now.`;
    return `${holds} A window pays ${amountWords(pot.pot, pot.precision)}: that is ${windows.toLocaleString("en-US")} more ${windows === 1n ? "window" : "windows"}.`;
};
