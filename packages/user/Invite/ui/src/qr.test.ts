import { describe, expect, it } from "vitest";

import { codewords, errorCorrection, formatBits, qr, versionBits, versionFor } from "./qr";

describe("the QR code of a link", () => {
    it("corrects errors as the standard's worked example does", () => {
        // ISO/IEC 18004, annex: "01234567" at 1-M has these data codewords and this remainder.
        const data = [0x10, 0x20, 0x0c, 0x56, 0x61, 0x80, 0xec, 0x11, 0xec, 0x11, 0xec, 0x11, 0xec, 0x11, 0xec, 0x11];
        expect(errorCorrection(data, 10)).toEqual([0xa5, 0x24, 0xd4, 0xc1, 0xed, 0x36, 0xc7, 0x87, 0x2c, 0x55]);
    });

    it("writes the format and version information of the standard's tables", () => {
        // Level M: masks 0 and 5; version 7.
        expect(formatBits(0)).toBe(0b101010000010010);
        expect(formatBits(5)).toBe(0b100000011001110);
        expect(versionBits(7)).toBe(0b000111110010010100);
    });

    it("chooses the smallest version that holds the link", () => {
        expect(versionFor(14)).toBe(1);
        expect(versionFor(15)).toBe(2);
        expect(versionFor(84)).toBe(5);
        expect(versionFor(85)).toBe(6);
        expect(versionFor(213)).toBe(10);
        expect(versionFor(214)).toBeUndefined();
    });

    it("fills each version's codewords exactly", () => {
        const totals = [26, 44, 70, 100, 134, 172, 196, 242, 292, 346];
        totals.forEach((total, i) => expect(codewords(new Uint8Array(5), i + 1).length).toBe(total));
    });

    it("draws a symbol of the version's size with its three finders", () => {
        const link = "https://invite.psibase.io/i/8f3k2a#Zq7mXw0aB3cD9eF1gH2iJ4";
        const modules = qr(link)!;
        const size = 17 + 4 * versionFor(new TextEncoder().encode(link).length)!;
        expect(modules.length).toBe(size);
        expect(modules.every((row) => row.length === size)).toBe(true);
        const finder = (top: number, left: number) => {
            for (let r = 0; r < 7; r++)
                for (let c = 0; c < 7; c++) {
                    const ring = Math.max(Math.abs(r - 3), Math.abs(c - 3));
                    expect(modules[top + r][left + c], `${top + r},${left + c}`).toBe(ring !== 2);
                }
        };
        finder(0, 0);
        finder(0, size - 7);
        finder(size - 7, 0);
        // The timing line alternates, and the one module that is always dark is dark.
        for (let i = 8; i < size - 8; i++) expect(modules[6][i]).toBe(i % 2 === 0);
        expect(modules[size - 8][8]).toBe(true);
        // The same link, the same symbol; another link, another.
        expect(qr(link)).toEqual(modules);
        expect(qr(link + "x")).not.toEqual(modules);
        expect(qr("x".repeat(300))).toBeUndefined();
    });
});
