// The page's amounts against THE PLUGIN'S OWN RULE: the cases are those of
// `amounts_are_exact_integers_of_ten_gwei` in
// ../../../client-plugin/api/src/lib.rs (its `units` and `eth`), value for
// value and refusal for refusal.
import { describe, expect, it } from "vitest";

import { amountText, etherText, unitsOf } from "./amount";

const MOST = 18446744073709551615n;

describe("an amount a person typed, in units", () => {
    it("reads what the plugin's `units` reads, to the same units", () => {
        expect(unitsOf("0.1")).toEqual({ units: 10_000_000n });
        expect(unitsOf(" 1 ETH ")).toEqual({ units: 100_000_000n });
        expect(unitsOf("0.00000001")).toEqual({ units: 1n });
        expect(unitsOf("184467440737.09551615")).toEqual({ units: MOST });
        // (Its own name for the token is taken off as the other is.)
        expect(unitsOf("0.008 eth")).toEqual({ units: 800_000n });
    });

    it("refuses what it refuses, in its words", () => {
        const notANumber = "an amount is a number of ETH, like 0.1";
        // Empty, a point with nothing on one side, a sign, another notation, a comma.
        for (const bad of ["", " ", ".", "1.", ".5", "-1", "+1", "1e3", "0x10", "1,5", "1.2.3", "one"]) expect(unitsOf(bad), bad).toEqual({ refusal: notANumber });
        // More than eight places.
        expect(unitsOf("0.000000001")).toEqual({ refusal: "an amount has at most eight decimal places (one unit is 10 gwei)" });
        // Nothing.
        for (const bad of ["0", "0.0", "0.00000000"]) expect(unitsOf(bad), bad).toEqual({ refusal: "an amount is more than nothing" });
        // An overflow: one unit more than the token holds, and a number no 64 bits hold.
        for (const bad of ["184467440737.09551616", "99999999999999999999999"]) expect(unitsOf(bad), bad).toEqual({ refusal: "that is more than the bridge's token can hold" });
    });
});

describe("units, as a person reads them", () => {
    it("is the decimal of eight places the plugin's `eth` writes, with the trailing zeros trimmed", () => {
        // (`eth` writes "0.00000001 ETH", "1.50000000 ETH".)
        expect(amountText(1n)).toBe("0.00000001");
        expect(amountText(150_000_000n)).toBe("1.5");
        expect(amountText(999_000n)).toBe("0.00999");
        expect(amountText(800_000n)).toBe("0.008");
        expect(amountText(100_000_000n)).toBe("1");
        expect(amountText(0n)).toBe("0");
        expect(amountText(123_456_789n)).toBe("1.23456789");
        expect(amountText(MOST)).toBe("184467440737.09551615");
    });

    it("reads back what it wrote", () => {
        for (const units of [1n, 999_000n, 123_456_789n, 100_000_000n, MOST]) expect(unitsOf(amountText(units))).toEqual({ units });
    });
});

describe("the ETH a call sends, said in wei", () => {
    it("is written as ETH, exactly", () => {
        expect(etherText("0")).toBe("0");
        expect(etherText("10000000000000000")).toBe("0.01");
        expect(etherText("100000000000000000")).toBe("0.1");
        expect(etherText("1000000000000000000")).toBe("1");
        expect(etherText("1")).toBe("0.000000000000000001");
        expect(etherText("1844674407370955161500000000000")).toBe("1844674407370.9551615");
        // (What is not digits is shown as it was said.)
        expect(etherText("a lot")).toBe("a lot");
    });
});
