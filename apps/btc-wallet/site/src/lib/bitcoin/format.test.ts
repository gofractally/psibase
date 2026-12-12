import { describe, expect, it } from "vitest";

import {
    AmountError,
    MAX_SATS,
    formatBtc,
    formatSats,
    groupAddress,
    parseBtc,
    parseSats,
    shorten,
} from "./format";

describe("formatting amounts", () => {
    it("shows satoshis as BTC without floating point", () => {
        expect(formatBtc(0n)).toBe("0");
        expect(formatBtc(1n)).toBe("0.00000001");
        expect(formatBtc(12_345n)).toBe("0.00012345");
        expect(formatBtc(150_000_000n)).toBe("1.5");
        expect(formatBtc(100_000_000n)).toBe("1");
        expect(formatBtc(100_000_000n, { fixed: true })).toBe("1.00000000");
        expect(formatBtc(-2_500n)).toBe("-0.000025");
        expect(formatBtc(MAX_SATS)).toBe("21,000,000");
        // Beyond what a double represents exactly.
        expect(formatBtc(2_099_999_999_999_999n)).toBe("20,999,999.99999999");
    });

    it("groups sats in thousands", () => {
        expect(formatSats(0n)).toBe("0");
        expect(formatSats(999n)).toBe("999");
        expect(formatSats(1_234_567n)).toBe("1,234,567");
        expect(formatSats(-1000n)).toBe("-1,000");
    });
});

describe("parsing amounts", () => {
    it("reads BTC figures exactly", () => {
        expect(parseBtc("1")).toBe(100_000_000n);
        expect(parseBtc("0.1")).toBe(10_000_000n);
        expect(parseBtc(".5")).toBe(50_000_000n);
        expect(parseBtc("1.")).toBe(100_000_000n);
        expect(parseBtc(" 0.00000001 ")).toBe(1n);
        expect(parseBtc("1,000.5")).toBe(100_050_000_000n);
        expect(parseBtc("0.1") + parseBtc("0.2")).toBe(parseBtc("0.3"));
        expect(parseBtc("21000000")).toBe(MAX_SATS);
    });

    it("refuses what is not an amount", () => {
        for (const bad of ["", ".", "abc", "-1", "1e3", "1.2.3", "0x10", "+1"])
            expect(() => parseBtc(bad), bad).toThrow(AmountError);
        expect(() => parseBtc("0.000000001")).toThrow(/8 decimal/);
        expect(() => parseBtc("21000000.00000001")).toThrow(/ever exist/);
        expect(() => parseBtc("9".repeat(40))).toThrow(/ever exist/);
    });

    it("reads whole sats", () => {
        expect(parseSats("546")).toBe(546n);
        expect(parseSats("1,000")).toBe(1000n);
        for (const bad of ["", "1.5", "-3", "ten"])
            expect(() => parseSats(bad), bad).toThrow(AmountError);
        expect(() => parseSats("2100000000000001")).toThrow(/ever exist/);
    });

    it("round-trips", () => {
        for (const n of [0n, 1n, 546n, 123_456_789n, MAX_SATS])
            expect(parseBtc(formatBtc(n))).toBe(n);
    });
});

describe("text helpers", () => {
    it("shortens and groups", () => {
        expect(shorten("bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu")).toBe(
            "bc1qcr8t…306fyu",
        );
        expect(shorten("short")).toBe("short");
        expect(groupAddress("bc1qcr8te4")).toEqual(["bc1q", "cr8t", "e4"]);
    });
});
