// @ts-check
// What a person types, turned into what Favor's plugin takes: a unit by its
// letters into the unit, an amount as decimal text into a whole number of
// the unit's smallest steps (by THE UNIT'S places: 2 for USD, 0 for JPY, 8
// for BTC), a part kept in percent into millionths. Every amount is exact:
// a BigInt, never a floating-point number, and nothing is rounded. What is
// not an amount of the unit is refused in words (as `favor_core::typed`
// refuses it for the terminal view).
import { written } from "./goodwill.mjs";

/** @typedef {import("./plugin").Unit} Unit */

/** The most an amount that is given or recorded may be, in a unit's smallest steps (the plugin's `MAX_AMOUNT`): the same for every unit. */
export const MAX = 9000000000000000n;

/**
 * The unit a person named by its letters ("usd", " PSI "), among the plugin's `units()`. Where Favor has none
 * written so, that is said.
 * @param {readonly Unit[]} units
 * @param {string} text
 * @returns {Unit}
 */
export function unitTyped(units, text) {
    const letters = text.trim().toUpperCase();
    if (!letters) throw new Error("Enter a unit by its letters, such as PSI, USD or HOUR.");
    const unit = units.find((unit) => unit.letters === letters);
    if (!unit) throw new Error(`Favor has no unit written ${letters}. Enter one by its letters, such as PSI, USD or HOUR.`);
    return unit;
}

/**
 * The amount a person typed, in whole steps of `unit`: digits, and after a point at most as many more as the unit
 * has places ("1.5" of a unit of 2 places is 150; a unit of no places takes no point). At most `MAX`.
 * @param {string} text
 * @param {Pick<Unit, "letters" | "places">} unit
 * @returns {bigint}
 */
export function typed(text, unit) {
    if (!/^\d+(?:\.\d+)?$/.test(text))
        throw new Error(unit.places ? "Enter an amount in digits, such as 5 or 2.5." : "Enter an amount in digits, such as 5.");
    const [whole, fraction = ""] = text.split(".");
    if (fraction.length > unit.places)
        throw new Error(unit.places ? `An amount in ${unit.letters} has at most ${unit.places} decimal ${unit.places === 1 ? "place" : "places"}.` : `An amount in ${unit.letters} is a whole number.`);
    const n = BigInt(whole) * 10n ** BigInt(unit.places) + BigInt(fraction.padEnd(unit.places, "0") || "0");
    if (n > MAX) throw new Error(`The most is ${written(MAX, unit.places)} ${unit.letters}.`);
    return n;
}

/**
 * An amount as decimal text for a field a person edits: `written` without the thousands' commas, which `typed`
 * reads back.
 * @param {bigint} amount
 * @param {number} places
 * @returns {string}
 */
export function decimal(amount, places) {
    return written(amount, places).replace(/,/g, "");
}

/**
 * The part kept of a favor passed on, typed in percent ("1", "0.25"), in millionths.
 * @param {string} value
 * @returns {number}
 */
export function ppm(value) {
    if (!/^\d+(?:\.\d{1,4})?$/.test(value))
        throw new Error("Enter a part with up to 4 decimal places, such as 1 or 0.25.");
    const [whole, fraction = ""] = value.split(".");
    const result = BigInt(whole) * 10000n + BigInt(fraction.padEnd(4, "0"));
    if (result > 1000000n) throw new Error("The part you keep is between 0% and 100%.");
    return Number(result);
}

/**
 * Millionths as percent: 2500 is "0.25".
 * @param {number} value
 * @returns {string}
 */
export function percent(value) {
    return decimal(BigInt(value), 4);
}
