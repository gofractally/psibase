import { test } from "node:test";
import assert from "node:assert/strict";
import {
    units,
    readUnits,
    decimal,
    display,
    ppm,
    percent,
} from "../src/money.mjs";
test("amounts remain exact through eight decimals", () => {
    for (const s of ["0", "1", "0.00000001", "42.50000001", "90000000"])
        assert.equal(units(decimal(units(s))), units(s));
    assert.equal(decimal(units("0.1") + units("0.2")), "0.3");
});
test("invalid and out of range amounts are rejected", () => {
    for (const s of ["-1", "NaN", "1e3", ".1", "1.", " 1", "1.000000001", "90000000.00000001"])
        assert.throws(() => units(s));
});
test("the part kept of a favor passed on converts exactly between percent and millionths", () => {
    assert.equal(ppm("0.0001"), 1);
    assert.equal(ppm("0.25"), 2500);
    assert.equal(ppm("100"), 1000000);
    assert.equal(percent(2500), "0.25");
    assert.throws(() => ppm("100.0001"));
    assert.throws(() => ppm("0.00001"));
});
test("display never rounds an amount", () => {
    assert.equal(display("12345678.00000001"), "12,345,678.00000001");
    assert.equal(display("5"), "5.00");
});
test("a figure the service works out can be larger than what one entry may be", () => {
    assert.equal(readUnits("180000000"), 18000000000000000n);
    assert.throws(() => units("180000000"));
});
