// An amount is read exactly, whatever its size.
import { describe, expect, it } from "vitest";

import { about, amount, atMost, clean, cleanAt, fieldText, fixed, grouped, parseAmount, priceDecimals, priceText, share, totalOf, totalText, typedFigure } from "./num";

describe("a share of what a loan has won or lost", () => {
    /** What it says, and "(nothing)" behind it where it says that it is nothing. */
    const says = (ppm: number, loss: boolean) => { const s = share(ppm, loss); return s.says + (s.nothing ? " (nothing)" : ""); }; // prettier-ignore
    it("is said to the nearest hundredth of a percent, a half away from nothing, with its sign: 6.569% lost reads −6.57%, where a cut read −6.56%", () => {
        // (the plugin's millionths: 65,690 lost; 65,650 and 65,649 won, either side of the half; 224,557 lost; half a hundredth lost, which is not nothing; a whole figure; a large one)
        expect([says(65_690, true), says(65_650, false), says(65_649, false), says(224_557, true), says(50, true), says(24_000, false), says(12_345_678, false)]).toEqual(["−6.57%", "+6.57%", "+6.56%", "−22.46%", "−0.01%", "+2.40%", "+1234.57%"]);
    });
    it("one that rounds to nothing has no sign and says that it is nothing: 0.00%, never −0.00%, of a loss and of a gain", () => {
        expect([share(0, true), share(49, true), share(0, false), share(49, false)]).toEqual(Array(4).fill({ says: "0.00%", nothing: true }));
    });
});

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
    it("has its token's own places where none are asked for: the smallest unit of a token of eight is read", () => {
        expect(amount(1n, 8)).toBe("0.00000001");
        expect(amount(2250n, 8)).toBe("0.0000225");
        expect(amount(1n, 4)).toBe("0.0001");
    });
});

describe("a price, and a figure that is worked out", () => {
    const written = (price: number) => fixed(price, priceDecimals(price));
    it("a price has four digits that say something, however small it is; a dear one has fewer places, as before", () => {
        // (One token of 4 places priced in one of 8 that is worth 100,000 of it: five places would make 0.00001 of all three.)
        expect([0.00001234, 0.0000075, 0.000016].map(written)).toEqual(["0.00001234", "0.000007500", "0.00001600"]);
        expect([0.004567, 0.0123456, 0.25, 0.999994].map(written)).toEqual(["0.004567", "0.01235", "0.25000", "0.99999"]);
        expect([1.2344, 64062.5, 100].map(written)).toEqual(["1.234", "64,062.50", "100.00"]);
        expect([priceDecimals(0), priceDecimals(1e-30)]).toEqual([5, 18]);
    });
    it("a price the plugin wrote as plain text is written as every price of the page: its whole part grouped, at least the page's places, and none of its own lost", () => {
        expect(["100625", "63828.125", "999", "1000", "1234567.5"].map((text) => priceText(text, 2))).toEqual(["100,625.00", "63,828.125", "999.00", "1,000.00", "1,234,567.50"]);
        // (a small price keeps every place the plugin wrote; with no places asked for, a whole figure has no point)
        expect([priceText("0.00000749", 5), priceText("0.5", 5), priceText("1000", 0), priceText("12,500.5", 2)]).toEqual(["0.00000749", "0.50000", "1,000", "12,500.50"]);
        // What is no plain decimal is left as it is.
        expect(["", "1e-7", "-5", "abc"].map((text) => priceText(text, 2))).toEqual(["", "1e-7", "-5", "abc"]);
    });
    it("a worked-out figure has four digits that say something, never more places than its token nor fewer than asked", () => {
        // (A pool's size in a token that is worth much: 0.6, not 1; fees of 0.0003, not 0.)
        expect([about(0.6, 8), about(0.0003, 8, 2), about(0.00034567, 8, 2), about(20.345, 8)]).toEqual(["0.6", "0.0003", "0.0003457", "20.35"]);
        expect([about(1234567.89, 4), about(1234.5678, 4, 2), about(0, 8, 2), about(-0.05, 8)]).toEqual(["1,234,568", "1,234.57", "0", "-0.05"]);
        expect([about(0.00004, 4, 2), about(2.34567, 2)]).toEqual(["0", "2.35"]);
    });
    it("the most of something has those four digits CUT, never rounded up: typed as it reads, it is not more than the most", () => {
        // (0.07516649 of a token of eight places: 0.07516, where a worked-out figure says 0.07517)
        expect([atMost(7_516_649n, 8), about(0.07516649, 8)]).toEqual(["0.07516", "0.07517"]);
        expect([atMost(4_839_876n, 4), atMost(4_839_226n, 4), atMost(123_456_789n, 4), atMost(99_996n, 2), atMost(40_000n, 4)]).toEqual(["483.9", "483.9", "12,345", "999.9", "4"]);
        // (all the places its token has and no more; a token with none; the smallest unit; nothing)
        expect([atMost(12_345n, 8), atMost(1_999n, 2), atMost(19_999n, 0), atMost(5n, 8), atMost(0n, 8)]).toEqual(["0.0001234", "19.99", "19,999", "0.00000005", "0"]);
        // (exact past 2^53 of its smallest units)
        expect(atMost(9_007_199_254_740_993n, 0)).toBe("9,007,199,254,740,993");
        for (const [atoms, places] of [[7_516_649n, 8], [4_839_876n, 4], [99_999n, 2], [1n, 8], [999_999_999n, 4]] as const) {
            const typed = parseAmount(atMost(atoms, places), places);
            expect([atoms, typed <= atoms, typed > 0n]).toEqual([atoms, true, true]);
        }
    });
});

describe("an order's total, as its field writes it", () => {
    it("a total that is not nought never reads 0: it has the places it needs, at least the market's and never more than its token has", () => {
        // (0.0002 of a token of eight places, in a market whose totals are read with three: the fault read "0")
        expect(totalText(20_000n, 8, 3)).toBe("0.0002");
        expect(totalText(1n, 8, 2)).toBe("0.00000001");
        expect(totalText(1n, 4, 2)).toBe("0.0001");
        // (a total of some size keeps the market's places and no more: 13,000.55 is not written to eight)
        expect(totalText(1_300_055_000_000n, 8, 2)).toBe("13000.55");
        expect(totalText(1_300_000_000_000n, 8, 2)).toBe("13000");
        // (a token of no places has none)
        expect(totalText(5n, 0, 2)).toBe("5");
        // (nought, or less: nothing is written)
        expect([totalText(0n, 8, 2), totalText(-5n, 8, 2)]).toEqual(["", ""]);
    });
    it("is cut, never rounded up: the field never says more than there is", () => {
        expect(totalText(129_999_999n, 8, 2)).toBe("1.299");
        expect(totalText(1_300_055_999_999n, 8, 2)).toBe("13000.55");
        expect(totalText(29_999n, 8, 3)).toBe("0.0002999");
        // (typed back as it reads, it is not more than the total)
        for (const [atoms, places] of [[129_999_999n, 8], [29_999n, 8], [999_999n, 4], [18446744073709551615n, 8]] as [bigint, number][]) expect(parseAmount(totalText(atoms, places, 2), places) <= atoms).toBe(true); // prettier-ignore
    });
    it("a total the page works out is the amount at its price, the two figures multiplied as they are written: exact, and cut at the token's smallest unit, never brought up to it", () => {
        expect(totalOf(0.0002, 1, 8, 3)).toBe("0.0002");
        // (a machine's product of these is 0.30000000000000004, and 56.99999999999999: neither is what the figures say)
        expect([totalOf(0.1, 3, 4, 2), totalOf(0.57, 100, 4, 2)]).toEqual(["0.3", "57"]);
        expect(totalOf(0.02, 64000, 4, 2)).toBe("1280");
        expect(totalOf(0.00001, 0.5, 8, 2)).toBe("0.000005");
        // (0.00000001 at 63,900 is 0.000639 of a token of four places: 0.0006, never 0; at 65,000 it is 0.00065: 0.0006 still, never 0.0007)
        expect([totalOf(0.00000001, 63900, 4, 2), totalOf(0.00000001, 65000, 4, 2), totalOf(0.00000001, 69999.9999, 4, 2)]).toEqual(["0.0006", "0.0006", "0.0006"]);
        // (785.08996 is 785.08 where totals are read with two places: the nearest unit of the token, 785.0900, would make it 785.09)
        expect(totalOf(0.01, 78508.996, 4, 2)).toBe("785.08");
        // (figures at their largest: eight places of each, and nothing is lost of their product)
        expect(totalOf(12345.12345678, 99999.99999999, 8, 2)).toBe("1234512345.67");
        expect([totalOf(0, 5, 8, 2), totalOf(5, 0, 8, 2), totalOf(NaN, 5, 8, 2), totalOf(5, Infinity, 8, 2), totalOf(-1, 5, 8, 2)]).toEqual(["", "", "", "", ""]);
    });
});

describe("a figure's field: grouped by three as it is typed", () => {
    it("the whole part is grouped with commas, the point and the places are as typed; nothing else is touched", () => {
        expect(["", "0", "999", "1000", "100000", "1234567", "1234567.891234", "1000.", "0.00001234", "12."].map(grouped)).toEqual(["", "0", "999", "1,000", "100,000", "1,234,567", "1,234,567.891234", "1,000.", "0.00001234", "12."]);
    });
    it("a digit typed: the number is plain, and the caret stays after the digit typed whatever commas come: at the end, in the middle, before the point; the places past the unit's are not taken", () => {
        // (what the field showed, what it holds after the key with the caret marked |, the places)
        const key = (shown: string, raw: string, places = 8, deleted: "back" | "forward" | null = null) => {
            const at = raw.indexOf("|"), typed = typedFigure(shown, raw.replace("|", ""), at, places, deleted); // prettier-ignore
            return [typed.plain, typed.text.slice(0, typed.caret) + "|" + typed.text.slice(typed.caret)];
        };
        expect(key("999", "9990|")).toEqual(["9990", "9,990|"]);
        expect(key("10,000", "10,0000|")).toEqual(["100000", "100,000|"]);
        expect(key("12,345", "12,9|345")).toEqual(["129345", "129|,345"]);
        expect(key("1,234.5", "71|,234.5")).toEqual(["71234.5", "71|,234.5"]);
        expect(key("1,234", "1,234.|")).toEqual(["1234.", "1,234.|"]);
        expect(key("1,234.56", "1,234.567|", 2)).toEqual(["1234.56", "1,234.56|"]);
        expect(key("", ".|")).toEqual(["0.", "0.|"]);
        expect(key("0", "05|")).toEqual(["5", "5|"]);
        expect(key("1.5", "1.5.|2")).toEqual(["1.52", "1.5|2"]);
        expect(key("12", "12.|", 0)).toEqual(["12", "12|"]);
    });
    it("a key that takes a digit out: the comma goes or moves with it and the caret stays at its digit; Backspace just after a comma takes the digit before the comma, Delete just before one the digit after it", () => {
        const key = (shown: string, raw: string, deleted: "back" | "forward" | null) => {
            const at = raw.indexOf("|"), typed = typedFigure(shown, raw.replace("|", ""), at, 8, deleted); // prettier-ignore
            return [typed.plain, typed.text.slice(0, typed.caret) + "|" + typed.text.slice(typed.caret)];
        };
        expect(key("1,000", "1,00|", "back")).toEqual(["100", "100|"]);
        expect(key("1,234,567", "1,23|,567", "back")).toEqual(["123567", "123|,567"]);
        expect(key("1,234", "1|234", "back")).toEqual(["234", "|234"]);
        expect(key("12,345", "12|345", "back")).toEqual(["1345", "1|,345"]);
        expect(key("1,234", "1|234", "forward")).toEqual(["134", "1|34"]);
        expect(key("12,345", "12|345", "forward")).toEqual(["1245", "1,2|45"]);
        // (a comma typed, or one taken out by nothing that deletes: the number stands)
        expect(key("1,234", "1,|,234", null)).toEqual(["1234", "1|,234"]);
        expect(key("1,234", "1|234", null)).toEqual(["1234", "1|,234"]);
    });
    it("what is pasted with commas, spaces or wide digits is the number it says, to the unit's places", () => {
        const pasted = (raw: string, places = 4) => typedFigure("", raw, raw.length, places, null);
        expect([pasted("100,000").plain, pasted(" 1 000 000.50 ").plain, pasted("１２３４.５").plain, pasted("1,234.567891").plain, pasted("abc").plain]).toEqual(["100000", "1000000.50", "1234.5", "1234.5678", ""]);
        expect([pasted("1,234.567891").text, pasted("1,234.567891").caret]).toEqual(["1,234.5678", 10]);
    });
    it("`clean` says what it always said, and `cleanAt` the caret in it", () => {
        expect([clean("1,234.5678", 2), clean("..5", 4), clean("007", 2), clean("12.9", 0), clean("a1b2", 2)]).toEqual(["1234.56", "0.5", "7", "12", "12"]);
        expect([cleanAt("1,234.5", 2, 3), cleanAt("007", 2, 2), cleanAt(".5", 2, 1), cleanAt("1.2.3", 4, 4), cleanAt("12.9", 0, 4)]).toEqual([["1234.5", 2], ["7", 0], ["0.5", 2], ["1.23", 3], ["12", 2]]);
    });
});
