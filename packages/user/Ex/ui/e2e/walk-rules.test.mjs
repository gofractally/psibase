// The node walk's own rules (walk-rules.mjs): what it decides with no browser and no chain.
import { describe, expect, test } from "vitest";
import { comesBackTo, marksOf, shownOf } from "./walk-rules.mjs";

describe("signed out: what is left of a person, and the way back", () => {
    test("a person's marks are the long figures of their own cells: a short one, a dash and words are nobody's", () => {
        const cells = ["prod.aurum", "999,999,999,889.9977", "—", "3,050", "prod.argent", "1,779.19574441", "0", "1,000,000", "12345678", "999,999,999,889.9977"];
        expect(marksOf(cells)).toEqual(["999,999,999,889.9977", "1,779.19574441", "12345678"]);
    });
    test("a figure of the person's drawn in a FRAME is found, with where; the tab's own page having none of it does not clear the tab", () => {
        const marks = ["999,999,999,889.9977", "1,779.19574441"];
        const page = { where: "the tab's page (home/@ex/)", text: "Welcome Sign in to open your apps." };
        const frame = { where: "a frame (ex/)", text: "Balances prod.aurum 999,999,999,889.9977 prod.argent 1,779.19574441" };
        expect(shownOf([page], marks)).toEqual([]);
        expect(shownOf([page, frame], marks)).toEqual(['"999,999,999,889.9977" in a frame (ex/)', '"1,779.19574441" in a frame (ex/)']);
        // (a visitor's page of the same market, with other figures, is nobody's)
        expect(shownOf([page, { where: "a frame (ex/)", text: "prod.aurum/prod.argent 4.172 Pool 696,626 Available —" }], marks)).toEqual([]);
    });
    test("the way back is the exchange at the place asked for: by its own address, or by Home's address of it; another app, another place or Home's front is not", () => {
        const place = "/?market=4&atab=balances";
        expect(comesBackTo("ex", place, place)).toBe(true);
        expect(comesBackTo("home", `/@ex${place}`, place)).toBe(true);
        expect(comesBackTo("ex", "/", place)).toBe(false);
        expect(comesBackTo("ex", "/?market=1&atab=balances", place)).toBe(false);
        expect(comesBackTo("home", "/", place)).toBe(false);
        expect(comesBackTo("home", place, place)).toBe(false);
        expect(comesBackTo("home", `/@tokens${place}`, place)).toBe(false);
        expect(comesBackTo("tokens", place, place)).toBe(false);
        expect(comesBackTo("", "", place)).toBe(false);
    });
});
