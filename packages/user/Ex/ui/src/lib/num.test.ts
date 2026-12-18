// An amount is read exactly, whatever its size.
import { describe, expect, it } from "vitest";

import { amount, fieldText, parseAmount } from "./num";

describe("an amount for reading", () => {
    it("is exact past 2^53 of its smallest units: nothing of a 64-bit balance is lost", () => {
        // 1,000,000,000,000.0001 at four decimals is 10^16 + 1 atoms; a number holds 10^16 and loses the 1.
        expect(amount(10n ** 16n + 1n, 4)).toBe("1,000,000,000,000.0001");
        expect(amount(18446744073709551615n, 4)).toBe("1,844,674,407,370,955.1615");
        expect(amount(18446744073709551615n, 0)).toBe("18,446,744,073,709,551,615");
        // What is typed and what a field is filled with were exact already: the three agree.
        expect(parseAmount("1000000000000.0001", 4)).toBe(10n ** 16n + 1n);
        expect(fieldText(10n ** 16n + 1n, 4)).toBe("1000000000000.0001");
    });
    it("is grouped, has at most the places asked for (rounded half up), and no trailing zeros", () => {
        expect(amount(0n, 4)).toBe("0");
        expect(amount(1000n, 4)).toBe("0.1");
        expect(amount(12345678900n, 4)).toBe("1,234,567.89");
        expect(amount(123449n, 4, 2)).toBe("12.34");
        expect(amount(123450n, 4, 2)).toBe("12.35");
        expect(amount(49n, 4, 2)).toBe("0");
        expect(amount(50n, 4, 2)).toBe("0.01");
        expect(amount(999999n, 4, 2)).toBe("100");
        expect(amount(123456789n, 8, 6)).toBe("1.234568");
        expect(amount(5n, 0, 4)).toBe("5");
        expect(amount(-15000n, 4)).toBe("-1.5");
    });
});
