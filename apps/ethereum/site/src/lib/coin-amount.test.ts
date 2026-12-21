// AN AMOUNT OF A COIN, WRITTEN AND READ: the one function that writes it,
// for every number of decimal places a coin can say (0 to 77, and none),
// against a rule written here another way (by division), and against
// figures written by hand; and what a person typed read back into the
// whole number.
import { describe, expect, it } from "vitest";

import { MOST, MOST_PLACES, coinText, coinUnits, hexOfUnits, unitsOfBytes, unitsOfHex } from "./coin-amount";

/** The same amount by another road: the whole part and the rest by division, digit by digit. */
const byDivision = (units: bigint, places: number): string => {
    const one = 10n ** BigInt(places);
    let rest = units % one;
    let fraction = "";
    for (let place = 0; place < places; place++) {
        rest *= 10n;
        fraction += (rest / one).toString();
        rest %= one;
    }
    while (fraction.endsWith("0")) fraction = fraction.slice(0, -1);
    return fraction ? `${units / one}.${fraction}` : `${units / one}`;
};

describe("an amount of a coin, written", () => {
    it("is the figures a person expects", () => {
        expect(coinText(0n, 18)).toBe("0");
        expect(coinText(1n, 18)).toBe("0.000000000000000001");
        expect(coinText(1_000_000_000_000_000_000n, 18)).toBe("1");
        expect(coinText(1_500_000_000_000_000_000n, 18)).toBe("1.5");
        expect(coinText(2_500_000_000n, 6)).toBe("2500");
        expect(coinText(40_000_001n, 6)).toBe("40.000001");
        expect(coinText(12_345n, 0)).toBe("12345");
        // A coin whose contract said no decimals: the whole number it is.
        expect(coinText(12_345n, null)).toBe("12345");
        // The most Ethereum counts, with the most places that still leave a digit before the point.
        expect(coinText(MOST, MOST_PLACES)).toBe("1.15792089237316195423570985008687907853269984665640564039457584007913129639935");
        expect(coinText(MOST, 0)).toBe("115792089237316195423570985008687907853269984665640564039457584007913129639935");
    });

    it("is exact for every number of places from 0 to 77, and what was written reads back as the same number", () => {
        const amounts = [0n, 1n, 9n, 10n, 1_000_000n, 123_456_789_012_345_678_901_234_567_890n, 10n ** 76n, 10n ** 77n, 10n ** 77n + 1n, MOST - 1n, MOST];
        let held = 0;
        for (let places = 0; places <= MOST_PLACES; places++) {
            // (One of each place alone: 0.000…1, and the unit itself.)
            for (const units of [...amounts, 10n ** BigInt(places), 10n ** BigInt(places) + 1n, 10n ** BigInt(places) - 1n]) {
                const written = coinText(units, places);
                expect(written, `${units} with ${places} places`).toBe(byDivision(units, places));
                expect(written).not.toMatch(/\.$|\..*0$/);
                expect(coinUnits(written, places), `${written} with ${places} places`).toEqual({ units });
                held++;
            }
        }
        expect(held).toBe(78 * 14);
    });
});

describe("an amount a person typed", () => {
    it("is the whole number of the coin's smallest part", () => {
        expect(coinUnits("1", 18)).toEqual({ units: 1_000_000_000_000_000_000n });
        expect(coinUnits(" 0.5 ", 18)).toEqual({ units: 500_000_000_000_000_000n });
        expect(coinUnits("40", 6)).toEqual({ units: 40_000_000n });
        expect(coinUnits("0.000001", 6)).toEqual({ units: 1n });
        expect(coinUnits("7", null)).toEqual({ units: 7n });
        // (Nothing is a number: whether nothing may be sent is the plugin's to say.)
        expect(coinUnits("0", 18)).toEqual({ units: 0n });
    });

    it("is refused, in words, where it is not an amount of this coin", () => {
        for (const typed of ["", " ", "abc", "1,5", "-1", "1.", ".5", "1e3", "0x10", "1.2.3"]) expect(coinUnits(typed, 18), typed).toEqual({ refusal: "an amount is a number, like 0.1" });
        expect(coinUnits("0.0000001", 6)).toEqual({ refusal: "this coin has at most 6 decimal places" });
        expect(coinUnits("0.15", 1)).toEqual({ refusal: "this coin has at most 1 decimal place" });
        expect(coinUnits("1.5", null)).toEqual({ refusal: "this coin has no decimal places: an amount of it is a whole number" });
        expect(coinUnits("1.5", 0)).toEqual({ refusal: "this coin has no decimal places: an amount of it is a whole number" });
        expect(coinUnits("115792089237316195423570985008687907853269984665640564039457584007913129639936", 0)).toEqual({ refusal: "that is more than Ethereum can count" });
        expect(coinUnits("115792089237316195423570985008687907853269984665640564039457584007913129639935", 0)).toEqual({ units: MOST });
    });
});

describe("an amount as the plugin carries it", () => {
    it("is 32 bytes with the big end first in an answer, and 64 hex digits in a call", () => {
        const bytes = new Uint8Array(32);
        bytes[31] = 1;
        bytes[30] = 2;
        expect(unitsOfBytes(bytes)).toBe(513n);
        expect(unitsOfBytes(new Uint8Array(32).fill(255))).toBe(MOST);
        expect(hexOfUnits(513n)).toBe(`${"0".repeat(60)}0201`);
        expect(hexOfUnits(MOST)).toBe("f".repeat(64));
        // (A call answers bytes as hex of either case.)
        expect(unitsOfHex("0DE0B6B3A7640000")).toBe(1_000_000_000_000_000_000n);
        expect(unitsOfHex(hexOfUnits(MOST))).toBe(MOST);
        expect([unitsOfHex(""), unitsOfHex("xyz"), unitsOfHex(undefined)]).toEqual([0n, 0n, 0n]);
    });
});
