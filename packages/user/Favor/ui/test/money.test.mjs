import { test } from "node:test";
import assert from "node:assert/strict";
import { MAX, decimal, percent, ppm, typed, unitTyped } from "../src/money.mjs";

// Units as the plugin's `units()` gives them (favor-core's table), and one of a single place for the wording.
const JPY = { code: 392, letters: "JPY", name: "Yen", places: 0 };
const USD = { code: 840, letters: "USD", name: "US Dollar", places: 2 };
const BTC = { code: 1000, letters: "BTC", name: "Bitcoin", places: 8 };
const PSI = { code: 1002, letters: "PSI", name: "PSI", places: 4 };
const HOUR = { code: 1003, letters: "HOUR", name: "hour", places: 2 };
const UNITS = [JPY, USD, BTC, PSI, HOUR];
const said = (fn) => {
    try {
        fn();
    } catch (error) {
        return error.message;
    }
    return "(nothing was refused)";
};

test("a unit a person types is found by its letters, whatever the case and the space around", () => {
    assert.equal(unitTyped(UNITS, "USD"), USD);
    assert.equal(unitTyped(UNITS, "usd").code, 840);
    assert.equal(unitTyped(UNITS, "  Hour ").code, 1003);
    assert.equal(unitTyped(UNITS, "psi").code, 1002);
    // The letters whole and exact: neither a part of them, nor the unit's name, nor its code.
    for (const other of ["US", "USDT", "HOURS", "hour s", "psi.", "840", "US Dollar"])
        assert.match(said(() => unitTyped(UNITS, other)), /^Favor has no unit written /, other);
});

test("a unit Favor does not have is refused in words that say what was typed and what to type", () => {
    assert.equal(said(() => unitTyped(UNITS, "hours")), "Favor has no unit written HOURS. Enter one by its letters, such as PSI, USD or HOUR.");
    assert.equal(said(() => unitTyped(UNITS, "  ")), "Enter a unit by its letters, such as PSI, USD or HOUR.");
    assert.equal(said(() => unitTyped([], "PSI")), "Favor has no unit written PSI. Enter one by its letters, such as PSI, USD or HOUR.");
});

test("an amount is read by its unit's places: 2 for USD, 8 for BTC, none for JPY", () => {
    // Two places.
    assert.equal(typed("19.5", USD), 1950n);
    assert.equal(typed("19.50", USD), 1950n);
    assert.equal(typed("0.01", USD), 1n);
    assert.equal(typed("5", USD), 500n);
    // Eight places: the same text is another number of steps.
    assert.equal(typed("5", BTC), 500000000n);
    assert.equal(typed("0.00000001", BTC), 1n);
    assert.equal(typed("42.50000001", BTC), 4250000001n);
    // No places: a whole number is its own steps.
    assert.equal(typed("1500", JPY), 1500n);
    assert.equal(typed("0", JPY), 0n);
    // Four, and leading zeros are only digits.
    assert.equal(typed("200", PSI), 2000000n);
    assert.equal(typed("007.5", PSI), 75000n);
});

test("more decimal places than the unit has are refused in words, never rounded or cut", () => {
    assert.equal(said(() => typed("19.505", USD)), "An amount in USD has at most 2 decimal places.");
    assert.equal(said(() => typed("0.000000001", BTC)), "An amount in BTC has at most 8 decimal places.");
    assert.equal(said(() => typed("1.5", JPY)), "An amount in JPY is a whole number.");
    assert.equal(said(() => typed("1.0", JPY)), "An amount in JPY is a whole number.");
    assert.equal(said(() => typed("1.25", { letters: "DIME", places: 1 })), "An amount in DIME has at most 1 decimal place.");
    // Zeros beyond the places are places too: nothing is dropped unseen.
    assert.equal(said(() => typed("1.500", USD)), "An amount in USD has at most 2 decimal places.");
});

test("what is not digits with at most one point between them is refused in words", () => {
    for (const text of ["", "-1", "+1", "NaN", "1e3", ".1", "1.", " 1", "1 ", "1,000", "1.2.3", "0x10", "١"]) {
        assert.equal(said(() => typed(text, USD)), "Enter an amount in digits, such as 5 or 2.5.", JSON.stringify(text));
        assert.equal(said(() => typed(text, JPY)), "Enter an amount in digits, such as 5.", JSON.stringify(text));
    }
});

test("the most an amount may be is the plugin's, in steps, whatever the unit; one step more is refused with the most in words", () => {
    assert.equal(MAX, 9000000000000000n);
    assert.equal(typed("9000000000000000", JPY), MAX);
    assert.equal(typed("90000000000000.00", USD), MAX);
    assert.equal(typed("90000000", BTC), MAX);
    assert.equal(typed("900000000000", PSI), MAX);
    assert.equal(said(() => typed("9000000000000001", JPY)), "The most is 9,000,000,000,000,000 JPY.");
    assert.equal(said(() => typed("90000000000000.01", USD)), "The most is 90,000,000,000,000 USD.");
    assert.equal(said(() => typed("90000000.00000001", BTC)), "The most is 90,000,000 BTC.");
    assert.equal(said(() => typed("900000000000.0001", PSI)), "The most is 900,000,000,000 PSI.");
    // A number far beyond what a JavaScript number holds is still read exactly, and refused.
    assert.equal(said(() => typed("123456789012345678901234567890", JPY)), "The most is 9,000,000,000,000,000 JPY.");
});

test("an amount is put in a field as text that reads back to the same amount", () => {
    assert.equal(decimal(1950n, 2), "19.5");
    assert.equal(decimal(123456700000001n, 8), "1234567.00000001");
    assert.equal(decimal(2000000n, 4), "200");
    assert.equal(decimal(1500n, 0), "1500");
    assert.equal(decimal(0n, 2), "0");
    for (const unit of UNITS)
        for (const amount of [0n, 1n, 10n, 1950n, 123456789n, MAX]) assert.equal(typed(decimal(amount, unit.places), unit), amount, `${amount} ${unit.letters}`);
});

test("the part kept of a favor passed on converts exactly between percent and millionths", () => {
    assert.equal(ppm("0.0001"), 1);
    assert.equal(ppm("0.25"), 2500);
    assert.equal(ppm("1"), 10000);
    assert.equal(ppm("100"), 1000000);
    assert.equal(ppm("0"), 0);
    assert.equal(percent(2500), "0.25");
    assert.equal(percent(10000), "1");
    assert.equal(percent(0), "0");
    assert.equal(percent(1000000), "100");
    assert.equal(said(() => ppm("100.0001")), "The part you keep is between 0% and 100%.");
    assert.equal(said(() => ppm("0.00001")), "Enter a part with up to 4 decimal places, such as 1 or 0.25.");
    assert.equal(said(() => ppm("-1")), "Enter a part with up to 4 decimal places, such as 1 or 0.25.");
});
