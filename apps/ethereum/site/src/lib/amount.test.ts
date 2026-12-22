// ETH's amounts against THE PLUGIN'S OWN RULE: the cases are those of
// `amounts_are_exact_integers_of_ten_gwei` in
// ../../../client-plugin/api/src/lib.rs (its `eth`), value for value. (What
// a person types is read in coin-amount.ts: coin-amount.test.ts.)
import { describe, expect, it } from "vitest";

import { amountText, etherText } from "./amount";

const MOST = 18446744073709551615n;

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
