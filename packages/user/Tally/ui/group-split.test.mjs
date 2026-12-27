import assert from "node:assert/strict";
import { test } from "node:test";

import { splitExpense } from "./src/lib/group-split.ts";

test("equal shares use member order for spare cents and skip exclusions", () => {
    assert.deepEqual(
        splitExpense("10.00", 2, "equal", ["1", "0", "1", "1"]).shares,
        ["334", "0", "333", "333"],
    );
    assert.deepEqual(splitExpense("1", 0, "equal", ["1", "1"]).shares, [
        "1",
        "0",
    ]);
});

test("fractional percentages and shares allocate by largest remainder", () => {
    assert.deepEqual(
        splitExpense("1", 2, "percentages", ["33.33", "33.33", "33.34"]).shares,
        ["33", "33", "34"],
    );
    assert.deepEqual(
        splitExpense(".05", 2, "shares", ["0.5", "1", "0"]).shares,
        ["2", "3", "0"],
    );
});

test("percentages show exactly how much is left or over as entries change", () => {
    const progress = (...values) =>
        splitExpense("20", 2, "percentages", values);
    assert.equal(progress("", "").error, "Total: 0% · 100% left");
    assert.equal(
        progress("33.33", "", "25").error,
        "Total: 58.33% · 41.67% left",
    );
    assert.equal(progress("75", "35").error, "Total: 110% · 10% over");
    assert.equal(
        progress("99.99999999", "").error,
        "Total: 99.99999999% · 0.00000001% left",
    );
    assert.deepEqual(progress("100", "").shares, ["2000", "0"]);
});

test("adjustments split the remainder equally and accept blanks as zero", () => {
    const split = (total, ...values) =>
        splitExpense(total, 2, "adjustment", values).shares;
    assert.deepEqual(split("20", "-2", ""), ["900", "1100"]);
    assert.deepEqual(split("20", "−2", ""), ["900", "1100"]);
    assert.deepEqual(split("11", "1", ""), ["600", "500"]);
    assert.deepEqual(split("20", "", ""), ["1000", "1000"]);
    assert.deepEqual(split("12", "+1.50", "-1.50", ""), ["550", "250", "400"]);
    assert.deepEqual(split("10", "-.50", ".50", ""), ["284", "383", "333"]);
    assert.deepEqual(split("20", "-20", ""), ["0", "2000"]);
});

test("exact amounts show what is left or over while filling in shares", () => {
    const progress = (...values) => splitExpense("20", 2, "amounts", values);
    assert.equal(progress("", "").error, "Total: 0 · 20 left");
    assert.equal(progress("6", "6", "").error, "Total: 12 · 8 left");
    assert.equal(progress("6", "14.01").error, "Total: 20.01 · 0.01 over");
    const done = progress("6", "14", "");
    assert.equal(done.summary, "Total: 20 · 0 left");
    assert.deepEqual(done.shares, ["600", "1400", "0"]);
    const dollars = splitExpense(
        "20",
        2,
        "amounts",
        ["6", "6"],
        (value) => `$${value / 100n}`,
    );
    assert.equal(dollars.error, "Total: $12 · $8 left");
});

test("exact amounts preserve full integer precision", () => {
    assert.deepEqual(
        splitExpense("184467440737095516.15", 2, "amounts", [
            "184467440737095516.14",
            ".01",
        ]).shares,
        ["18446744073709551614", "1"],
    );
});

test("reject invalid totals and splits instead of rounding user input", () => {
    for (const args of [
        ["0", 2, "equal", ["1", "1"]],
        ["1.01", 0, "equal", ["1", "1"]],
        ["18446744073709551616", 0, "shares", ["1", "2"]],
        ["1", 2, "amounts", [".5", ".49"]],
        ["1", 2, "amounts", [".001", ".999"]],
        ["1", 2, "percentages", ["50", "49.99"]],
        ["1", 2, "shares", ["-1", "2"]],
        ["1", 2, "adjustment", ["-2", ""]],
        ["1", 2, "adjustment", [".001", ""]],
        ["1", 2, "adjustment", ["-", ""]],
        ["1", 2, "adjustment", ["--1", ""]],
        ["1", 2, "equal", ["0", "0"]],
    ])
        assert.ok(splitExpense(...args).error);
});

test("splitting never loses or creates raw units", () => {
    for (let total = 1; total <= 1000; total++) {
        const weights = [total % 3, 1, total % 11, 7].map(String);
        const { shares } = splitExpense(String(total), 0, "shares", weights);
        assert.equal(
            shares.reduce((n, share) => n + BigInt(share), 0n),
            BigInt(total),
        );
        if (weights[0] === "0") assert.equal(shares[0], "0");
    }
});
