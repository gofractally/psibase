import { describe, expect, it } from "vitest";

import {
    NO_TAG,
    TAG_IS_NOT_A_WORD,
    TAG_NOTE,
    tagArg,
    tagOf,
    typedTag,
} from "./addresses";
import { zTag } from "./schemas";

// (How one token's addresses are grouped, what a row is called, its terms
// in plain words and what its user can do with it were tested here while
// the page computed them. They are the wallet's client plugin's now:
// Tokens/client-plugin/tests/groups.rs; what the page draws of them is
// components/balance-groups.test.tsx, from the cases every view is held to.)

// The codes of two names (`psio::compress_name::name_to_number`;
// Tokens/client-plugin/api: `tag_of_name`). A short name's is small; a
// longer one's is past 2^53.
const SAVINGS = "2218435412";
const HOLIDAY = "27225663367996035";

describe("a tag is a number of 64 bits, kept exactly", () => {
    it("is its decimal digits on the page, whichever way the plugin wrote it", () => {
        // Up to 2^53 - 1 the plugin writes a bare number; past it, digits.
        expect(tagOf(0)).toBe(NO_TAG);
        expect(tagOf(7)).toBe("7");
        expect(tagOf(Number.MAX_SAFE_INTEGER)).toBe("9007199254740991");
        expect(tagOf("9007199254740993")).toBe("9007199254740993");
        expect(tagOf("18446744073709551615")).toBe("18446744073709551615");
        expect(zTag.parse(7)).toBe("7");
        expect(zTag.parse("18446744073709551615")).toBe("18446744073709551615");
        // Not a tag: a float that lost its last digits, a fraction, a
        // negative, more than 64 bits hold, a leading zero, hex, text.
        for (const bad of [
            Number("9007199254740993"),
            2 ** 53,
            1.5,
            -1,
            "18446744073709551616",
            "007",
            "0x10",
            "ff",
            "",
            null,
            undefined,
        ]) {
            expect(tagOf(bad), String(bad)).toBeUndefined();
            expect(zTag.safeParse(bad).success, String(bad)).toBe(false);
        }
    });

    it("keeps two tags past 2^53 apart, and hands each back as it came", () => {
        const one = "9007199254740993";
        const other = "9007199254740992";
        // As floats they are one number: that is what must never happen.
        expect(Number(one)).toBe(Number(other));
        expect(tagOf(one)).not.toBe(tagOf(other));
        expect(tagArg(tagOf(one)!)).toBe(one);
        expect(tagArg(tagOf(other)!)).toBe(other);
        expect(tagArg("18446744073709551615")).toBe("18446744073709551615");
        // Where a number is exact, a bare number (the plugin's JSON takes a
        // bare number only up to 2^53 - 1).
        expect(tagArg(NO_TAG)).toBe(0);
        expect(tagArg("7")).toBe(7);
        expect(tagArg("9007199254740991")).toBe(9007199254740991);
        expect(JSON.stringify({ tag: tagArg(one) })).toBe(`{"tag":"${one}"}`);
    });

    it("is its decimal digits here, whatever it is the code of: a name is typed, never read back by the page", () => {
        expect(BigInt(HOLIDAY) > BigInt(Number.MAX_SAFE_INTEGER)).toBe(true);
        expect(tagArg(HOLIDAY)).toBe(HOLIDAY);
        // A tag as digits is typed back to itself, the code of a name too.
        for (const tag of ["1", "3", "8", "167", "255", SAVINGS, HOLIDAY, "18446744073709551615"])
            expect(typedTag(tag).tag, tag).toBe(tag);
    });
});

describe("a tag as a person types it", () => {
    it("is nothing or a number", () => {
        expect(typedTag("")).toEqual({ tag: NO_TAG });
        expect(typedTag("   ")).toEqual({ tag: NO_TAG });
        expect(typedTag("0")).toEqual({ tag: NO_TAG });
        expect(typedTag("8422771")).toEqual({ tag: "8422771" });
        expect(typedTag(" 17293822569102704647 ")).toEqual({
            tag: "17293822569102704647",
        });
    });

    it("refuses a word in the plugin's sentence: it is never turned into the number it is the code of", () => {
        expect(TAG_IS_NOT_A_WORD).toBe(
            "A tag here is a number. A word is only the name of one of your own sub-accounts.",
        );
        // A name (in capitals too), a name with digits and a hyphen, what
        // is no name at all: a space inside, another script, a hyphen
        // first, 19 characters, hex, a digit first, a sign.
        for (const typed of [
            "demo",
            " Demo ",
            "DEMO",
            "savings",
            "rent-2027",
            "my savings",
            "épargne",
            "貯金",
            "-a",
            "abcdefghijklmnopqrs",
            "0xff",
            "1st",
            "-1",
        ])
            expect(typedTag(typed), typed).toEqual({ problem: TAG_IS_NOT_A_WORD });
        // The fixed note under the field says the same thing shortly,
        // and names no number for any word.
        expect(TAG_NOTE).toBe("A tag is a number.");
    });

    it("refuses digits that are no tag's number", () => {
        for (const typed of ["18446744073709551616", "007"])
            expect(typedTag(typed).problem, typed).toBe(
                `${typed} is not a tag's number: a tag is a whole number up to 18446744073709551615, written without leading zeros.`,
            );
    });
});
