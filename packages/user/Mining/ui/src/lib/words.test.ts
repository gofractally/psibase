import { describe, expect, it } from "vitest";

import { fromWire, toWire } from "./plugin";
import { amountWords, rateWords, shortHex, waitWords } from "./words";
import { expectedHashes, headerFor, withNonce, withTime } from "../miner/header";

describe("the page's figures as words", () => {
    it("says a rate", () => {
        expect(rateWords(0)).toBe("0");
        expect(rateWords(950)).toBe("950");
        expect(rateWords(1_200_000)).toBe("1.2 million");
        expect(rateWords(48_000_000)).toBe("48 million");
        expect(rateWords(3.4e9)).toBe("3.4 billion");
    });

    it("says how long a proof is expected to take, plainly, whatever it is", () => {
        expect(waitWords(0)).toBe("not known yet");
        expect(waitWords(0.4)).toBe("under a second");
        expect(waitWords(40)).toBe("about 40 seconds");
        expect(waitWords(60)).toBe("about 1 minute");
        expect(waitWords(3 * 3600)).toBe("about 3 hours");
        expect(waitWords(12 * 365.25 * 86400)).toBe("about 12 years");
        expect(waitWords(1e15)).toBe("longer than a thousand years");
    });

    it("puts the point in an amount", () => {
        expect(amountWords(0n, 4)).toBe("0");
        expect(amountWords(1_000_000n, 4)).toBe("100");
        expect(amountWords(1_250_000n, 4)).toBe("125");
        expect(amountWords(12_345n, 4)).toBe("1.2345");
        expect(amountWords(500n, 4)).toBe("0.05");
        expect(amountWords(7n, 0)).toBe("7");
    });

    it("keeps bytes as bytes and makes hex only at the plugin's wire and on screen", () => {
        const bytes = Uint8Array.from([0, 1, 0xab, 0xff]);
        expect(toWire(bytes)).toBe("0001abff");
        expect(Array.from(fromWire("0001ABFF"))).toEqual([0, 1, 0xab, 0xff]);
        expect(shortHex(bytes, 4)).toBe("0001…");
    });
});

describe("a direct proof's header", () => {
    it("has the commitment as its merkle root and only time and nonce left to change", () => {
        const commitment = Uint8Array.from({ length: 32 }, (_, i) => i + 1);
        const header = headerFor(commitment);
        expect(header.length).toBe(80);
        expect(Array.from(header.slice(36, 68))).toEqual(Array.from(commitment));
        const other = withNonce(withTime(header, 0x01020304), 0xa0b0c0d0);
        // The first 64 bytes, which are hashed once for a commitment, are untouched.
        expect(Array.from(other.slice(0, 68))).toEqual(Array.from(header.slice(0, 68)));
        expect(Array.from(other.slice(68, 72))).toEqual([4, 3, 2, 1]);
        expect(Array.from(other.slice(76, 80))).toEqual([0xd0, 0xc0, 0xb0, 0xa0]);
        expect(() => headerFor(new Uint8Array(31))).toThrow();
    });

    it("knows how many hashes a target takes", () => {
        const sixteenth = new Uint8Array(32).fill(0xff);
        sixteenth[0] = 0x0f;
        expect(expectedHashes(sixteenth)).toBeCloseTo(16, 6);
    });
});
