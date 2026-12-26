import { describe, expect, it } from "vitest";

import { isShortName, shortFromHandle, shortName } from "./names";

describe("a market's short name for a token", () => {
    it("what is typed is shaped as it is typed: a small letter is a capital, what is neither a letter nor a digit is not taken, nor is a ninth character", () => {
        expect(["btc", "Btc-Main", " u s d ", "usd.27!", "ABCDEFGHIJ", "é1ü2", ""].map(shortName)).toEqual(["BTC", "BTCMAIN", "USD", "USD27", "ABCDEFGH", "12", ""]);
    });
    it("one that may stand is as the shaping leaves it, and is not empty", () => {
        expect(["BTC", "A", "ABCDEFGH", "USD27", "9"].map(isShortName)).toEqual([true, true, true, true, true]);
        expect(["", "btc", "BT C", "BTC-1", "ABCDEFGHI", "ÉA"].map(isShortName)).toEqual([false, false, false, false, false, false]);
    });
    it("the one offered for a token is its handle's own name, which follows its issuer's and a dot; a handle of no issuer is its own name", () => {
        expect(["psi", "mybank.usd", "bridge-a.btc-main", "intercontinentalexchange+255.usd-savings-2027-a"].map(shortFromHandle)).toEqual(["PSI", "USD", "BTCMAIN", "USDSAVIN"]);
    });
});
