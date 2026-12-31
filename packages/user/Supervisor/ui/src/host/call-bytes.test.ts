// @vitest-environment node
// Bytes in a host call, at the edge where they are text (call-bytes.ts): made of an argument, and written for an
// answer.
import { describe, expect, it } from "vitest";

import { bytesOfCall, hexOfBytes } from "./call-bytes";

describe("`bytesOfCall`: the bytes of a host call's argument", () => {
    it("hex in capitals, in small letters and in both is the same bytes, in a Uint8Array; so is a list of the numbers", () => {
        const bytes = Uint8Array.of(0x00, 0x0a, 0xbc, 0xff);
        for (const written of ["000ABCFF", "000abcff", "000aBcfF", [0, 10, 188, 255]]) {
            const read = bytesOfCall(written);
            expect([read instanceof Uint8Array, read]).toEqual([true, bytes]);
        }
    });

    it("the empty text and the empty list are no bytes at all: an array of none", () => {
        expect([bytesOfCall(""), bytesOfCall([])]).toEqual([new Uint8Array(0), new Uint8Array(0)]);
    });

    it("what is no bytes is undefined: half a byte, another letter, `0x`, a space, a list that holds what is no byte, and what is neither text nor a list", () => {
        const not = ["abc", "zz", "0x00", " 00", "00 ", [256], [-1], [1.5], ["0a"], [null], 7, null, undefined, { 0: 1, length: 1 }, new Uint8Array(2), true];
        // THE FAULT: a value that is no bytes is read as some (cut off, or as none).
        expect(not.map((value) => bytesOfCall(value))).toEqual(not.map(() => undefined));
    });

    it("the array is a new one: the list handed in is not what is answered", () => {
        const list = [1, 2, 3];
        const read = bytesOfCall(list)!;
        list[0] = 9;
        expect(read).toEqual(Uint8Array.of(1, 2, 3));
    });
});

describe("`hexOfBytes`: bytes as a host call's answer carries them", () => {
    it("small letters, two a byte, a zero in front where a byte is under 16; of an array cut out of a larger buffer, its own bytes alone", () => {
        expect(hexOfBytes(Uint8Array.of(0x00, 0x0a, 0xbc, 0xff))).toBe("000abcff");
        expect(hexOfBytes(new Uint8Array(0))).toBe("");
        expect(hexOfBytes(Uint8Array.of(0xee, 1, 2, 0xee).subarray(1, 3))).toBe("0102");
    });
});
