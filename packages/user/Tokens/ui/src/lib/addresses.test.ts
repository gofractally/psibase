import { describe, expect, it } from "vitest";

import {
    NAME_TOO_LONG,
    NOT_A_NAME,
    NO_TAG,
    nameOfTag,
    tagArg,
    tagOf,
    tagText,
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
const SAVINGS = typedTag("savings").tag!;
const HOLIDAY = typedTag("holiday-fund").tag!;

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

    it("is shown as nothing, as the name it is the code of, or as its decimal digits", () => {
        expect(tagText(NO_TAG)).toBe("");
        expect(SAVINGS).toBe("2218435412");
        expect(nameOfTag(SAVINGS)).toBe("savings");
        expect(tagText(SAVINGS)).toBe("savings");
        expect(HOLIDAY).toBe("27225663367996035");
        expect(BigInt(HOLIDAY) > BigInt(Number.MAX_SAFE_INTEGER)).toBe(true);
        expect(tagText(HOLIDAY)).toBe("holiday-fund");
        expect(tagArg(HOLIDAY)).toBe(HOLIDAY);
        // A number that is no name's code: its digits, never hex.
        expect(nameOfTag("1")).toBeUndefined();
        expect(tagText("1")).toBe("1");
        // One past a name's code is not that name.
        const beside = (BigInt(SAVINGS) + 1n).toString();
        expect(tagText(beside)).not.toBe("savings");
        // Every tag is shown one way and typed back to itself.
        for (const tag of ["1", "7", "255", SAVINGS, HOLIDAY, beside, "18446744073709551615"])
            expect(typedTag(tagText(tag)).tag, tag).toBe(tag);
    });
});

describe("a tag as a person types it", () => {
    it("is nothing, a number, or a name in lower case", () => {
        expect(typedTag("")).toEqual({ tag: NO_TAG });
        expect(typedTag("   ")).toEqual({ tag: NO_TAG });
        expect(typedTag("0")).toEqual({ tag: NO_TAG });
        expect(typedTag(" 17293822569102704647 ")).toEqual({
            tag: "17293822569102704647",
        });
        // Capitals typed are the same name: a name has none.
        for (const typed of ["savings", "Savings", "SAVINGS", "  savings "])
            expect(typedTag(typed), typed).toEqual({ tag: SAVINGS });
        expect(typedTag("rent-2027").tag).toBe(typedTag("RENT-2027").tag);
        expect(typedTag("savings").tag).not.toBe(typedTag("saving").tag);
    });

    it("refuses what is neither, in the plugin's sentences", () => {
        // A space inside, another script, a digit or a hyphen first, two
        // hyphens together, 19 characters, hex.
        for (const typed of [
            "my savings",
            "épargne",
            "貯金",
            "-a",
            "a--b",
            "abcdefghijklmnopqrs",
            "0xff",
            "1st",
        ])
            expect(typedTag(typed), typed).toEqual({
                problem: `a tag is a number or a name: ${NOT_A_NAME}`,
            });
        // The right shape, and a code that needs more than 64 bits.
        expect(typedTag("Q9q9q9q9q9q9q9q9q9")).toEqual({
            problem: `a tag is a number or a name: ${NAME_TOO_LONG}`,
        });
        // Digits that are no tag's number.
        for (const typed of ["18446744073709551616", "007"])
            expect(typedTag(typed).problem, typed).toBe(
                `${typed} is not a tag's number: a tag is a whole number up to 18446744073709551615, written without leading zeros`,
            );
    });
});
