import { describe, expect, it } from "vitest";

import { ARRIVED_BY_LINK, FROM_LIST, argumentsWords, broughtByLink } from "./staged-arguments";

describe("an action's arguments", () => {
    // THE FAULT: the page showed who, which service and which method, and nothing of what the action carries.
    it("are said as what the page can say of them: how many packed bytes, and that they could not be shown", () => {
        expect(argumentsWords("0a0b0c")).toBe("3 packed bytes, could not be shown");
        expect(argumentsWords("0A0B0C0D")).toBe("4 packed bytes, could not be shown");
        expect(argumentsWords("00")).toBe("1 packed byte, could not be shown");
        expect(argumentsWords("")).toBe("None");
    });
    it("that are not bytes as the service writes them (hex) are said so, with no number made up", () => {
        for (const text of ["0g", "abc", "0x0a", " 0a"]) expect(argumentsWords(text), text).toBe("Could not be shown");
    });
});

describe("how the page was reached", () => {
    // THE FAULT: nothing said that an address, which anybody can write, chose the transaction the buttons act on.
    it("is by a link unless the list's own press said so in the router's state; the address is never asked", () => {
        expect(broughtByLink(FROM_LIST)).toBe(false);
        expect(broughtByLink({ fromList: true, more: 1 })).toBe(false);
        for (const state of [null, undefined, {}, { fromList: false }, { fromList: "true" }, "fromList", 1, []]) expect(broughtByLink(state), JSON.stringify(state)).toBe(true);
        expect(ARRIVED_BY_LINK).toBe("A link brought you to this transaction. Read it before you accept.");
    });
});
