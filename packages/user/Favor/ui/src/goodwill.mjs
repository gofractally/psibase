// @ts-check
// The figures of "Extend good will" (welcome.html): what a new account is
// shown before it offers the account that invited it good will in return,
// and the two calls of Favor's plugin that the step makes. Nothing here
// touches the page, so that it is tested alone.
//
// A UNIT IS ITS CODE and AN AMOUNT A WHOLE NUMBER OF THE UNIT'S SMALLEST
// STEPS, as Favor keeps them and its plugin takes and gives them
// (client-plugin/api/src/lib.rs: `unit: u16`, amounts `u64`). In JSON such
// an amount is a number, or decimal text where a number would not be exact.
// Here each is a BigInt, and nothing is a floating-point number.
//
// CHECKED BY tsc (`@ts-check`): the two calls made here are typed by the
// plugin's own maps (plugin.ts), so a call the plugin does not have, or an
// argument it does not take, stops the page's build. It stays JavaScript
// because its test runs it under Node as it is (test/goodwill.test.mjs).

/** @typedef {import("./plugin").FavorMethods} FavorMethods */
/**
 * One call of Favor's plugin, as `clientPlugin<FavorMethods, FavorEvents>().call` is, for the two methods read here.
 * @typedef {<K extends "units" | "tie">(method: K, args: FavorMethods[K]["args"]) => Promise<FavorMethods[K]["result"]>} Call
 */

/** The unit an invite's favor is recorded in: PSI, by its code (the service's `INVITE_UNIT`, `favor_core::PSI`). */
export const UNIT = 1002;

/**
 * What is offered, in whole PSI, when no favor of the inviter's is on record between the two accounts: the screen
 * then has no figure of the chain to return "the same" of, and offers this. With a favor on record the offer is
 * that favor's amount, and this is not used.
 */
export const DEFAULT_OFFER = 200n;

/**
 * An amount as the plugin gives it, as a BigInt. Absent or empty: 0. Anything that is not a whole number is refused.
 * @param {unknown} value
 * @returns {bigint}
 */
export function steps(value) {
    if (value === undefined || value === null || value === "") return 0n;
    if (typeof value === "number" && Number.isSafeInteger(value) && value >= 0) return BigInt(value);
    if (typeof value === "string" && /^(0|[1-9]\d{0,19})$/.test(value)) return BigInt(value);
    throw new Error("Favor gave an amount that is not a whole number.");
}

/**
 * An amount written for a person in a unit whose smallest step is `places` decimal places of it: the whole part in
 * thousands, and of the fraction no more than is not zero. 2000000 at 4 places: "200". 15050 at 4: "1.505".
 * @param {bigint} amount
 * @param {number} places
 * @returns {string}
 */
export function written(amount, places) {
    const scale = 10n ** BigInt(places);
    const fraction = places ? (amount % scale).toString().padStart(places, "0").replace(/0+$/, "") : "";
    return (amount / scale).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ",") + (fraction ? "." + fraction : "");
}

/**
 * `shown`: the favor the inviter showed this account, as Favor has it between the two in `UNIT` (the tie's
 * `shown_to_you`; 0 or absent: none on record). `extended`: what this account already extends the inviter there
 * (`you_extend`; 0 or absent: nothing). `places`: the unit's.
 *
 * - `shown`: that favor, or null: none on record, and NO FIGURE IS MADE UP for it (the line is not drawn).
 * - `offer`: the good will to extend: the same as was shown, else `DEFAULT_OFFER`.
 * - `back`: how much can then flow back to the inviter through the two: first the favor returning, then the good will.
 * - `already`: what is extended already, or null. Then there is nothing to offer here.
 * @param {unknown} shown
 * @param {unknown} extended
 * @param {number} places
 */
export function figures(shown, extended, places) {
    const favor = steps(shown) > 0n ? steps(shown) : null;
    const offer = favor ?? DEFAULT_OFFER * 10n ** BigInt(places);
    const already = steps(extended) > 0n ? steps(extended) : null;
    return { shown: favor, offer, back: (favor ?? 0n) + offer, already };
}

/**
 * What the step shows of the account's tie with `inviter`, read through `call` (the plugin's): the unit as the
 * plugin's `units()` has it (its letters and its places), the tie in that unit (null where there is none), and
 * the figures.
 * @param {Call} call
 * @param {string} inviter
 */
export async function read(call, inviter) {
    const unit = (await call("units", {})).find((unit) => unit.code === UNIT);
    if (!unit) throw new Error("Favor has no unit for an invite's favor.");
    const tie = await call("tie", { peer: inviter, unit: UNIT });
    return { unit, tie, ...figures(tie?.shown_to_you, tie?.you_extend, unit.places) };
}

/**
 * The press: `offer` of good will extended to `inviter`, as the plugin's `extend` takes it. What the tie already
 * says of passing favors on stays as it is; a new one passes them on and keeps nothing, as the inviter's does.
 * The amount goes as its digits (a template of a BigInt: what the plugin's `u64` takes as text).
 * @param {string} inviter
 * @param {bigint} offer
 * @param {Pick<import("./plugin").Tie, "your_fee_ppm" | "your_forwarding"> | null} tie
 * @returns {FavorMethods["extend"]["args"]}
 */
export const extending = (inviter, offer, tie) => ({
    peer: inviter,
    unit: UNIT,
    amount: `${offer}`,
    fee_ppm: tie?.your_fee_ppm ?? 0,
    forwarding: tie?.your_forwarding ?? true,
});
