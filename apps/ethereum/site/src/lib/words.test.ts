import { describe, expect, it } from "vitest";

import { addressText, hexText } from "./address";
import { countText, percentText, signedCount, signedText, timeText, withdrawalState } from "./words";

describe("a withdrawal's state, in a few words", () => {
    const batches = [
        { nonce: 1n, gathered: 0b101 },
        { nonce: 0n, gathered: 0b011 },
    ];
    it("says each state the plugin says", () => {
        expect(withdrawalState({ status: 0, batch: null }, batches, 3)).toBe("waiting for a batch");
        expect(withdrawalState({ status: 1, batch: 0n }, batches, 3)).toBe("in batch 0, signed 2 of 3");
        expect(withdrawalState({ status: 2, batch: 0n }, batches, 3)).toBe("paid");
        expect(withdrawalState({ status: 3, batch: null }, batches, 3)).toBe("cancelled");
    });
    // THE FAULT THIS CATCHES: the signatures of another batch said of this one.
    it("counts the signatures of its own batch, and says none of a batch that is not among those shown", () => {
        expect(withdrawalState({ status: 1, batch: 1n }, batches, 3)).toBe("in batch 1, signed 2 of 3");
        expect(withdrawalState({ status: 1, batch: 1n }, [{ nonce: 1n, gathered: 0b100 }], 3)).toBe("in batch 1, signed 1 of 3");
        expect(withdrawalState({ status: 1, batch: 7n }, batches, 3)).toBe("in batch 7");
    });
    it("names a state it does not know by its number", () => {
        expect(withdrawalState({ status: 9, batch: null }, [], 3)).toBe("state 9");
    });
    it("counts the signers whose bit is set", () => {
        expect([0, 0b001, 0b010, 0b011, 0b100, 0b111].map(signedCount)).toEqual([0, 1, 1, 2, 1, 3]);
        expect(signedText(0, 3)).toBe("signed 0 of 3");
        expect(signedText(0b110, 3)).toBe("signed 2 of 3");
    });
});

describe("figures", () => {
    it("writes a share in hundredths of a percent as a percentage", () => {
        expect([10, 5000, 25, 100, 1, 0, 10000, 150].map(percentText)).toEqual(["0.1%", "50%", "0.25%", "1%", "0.01%", "0%", "100%", "1.5%"]);
    });
    it("writes a count with its thousands", () => {
        expect(countText(26673412n)).toBe("26,673,412");
        expect(countText(9010n)).toBe("9,010");
        expect(countText(32)).toBe("32");
    });
    it("writes a time by the clock it is given", () => {
        const utc = new Intl.DateTimeFormat("en-GB", { dateStyle: "medium", timeStyle: "medium", timeZone: "UTC" });
        expect(timeText(1700108120n, utc)).toBe("16 Nov 2023, 04:15:20");
    });
});

describe("an Ethereum address and a hex value", () => {
    // The addresses of EIP-55 itself, and the walk's own (the second account of a development node).
    const checksummed = [
        "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed",
        "0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359",
        "0xdbF03B407c01E7cD3CBea99509d93f8DDDC8C6FB",
        "0xD1220A0cf47c7B9Be7A2E6BA89F429762e7b9aDb",
        "0xFFcf8FDEE72ac11b5c542428B35EEF5769C409f0",
    ];
    it("is shown whole, with 0x, in the checksum form, from the 40 digits the plugin says", () => {
        for (const address of checksummed) expect(addressText(address.slice(2).toLowerCase())).toBe(address);
        // (Given with 0x, or in capitals: the same address.)
        expect(addressText(checksummed[0].toUpperCase().replace("0X", "0x"))).toBe(checksummed[0]);
        for (const address of checksummed) expect(addressText(address)).toHaveLength(42);
    });
    it("shows what is not an address as it was said", () => {
        expect(addressText("0x12")).toBe("0x12");
        expect(addressText("")).toBe("");
    });
    it("writes hex with 0x, in lower case, whole", () => {
        expect(hexText("8A2E1F6D00FF10")).toBe("0x8a2e1f6d00ff10");
        expect(hexText("0xAB")).toBe("0xab");
        expect(hexText("e7".repeat(32))).toBe(`0x${"e7".repeat(32)}`);
    });
});
