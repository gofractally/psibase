// WHAT THE PAGE STILL SAYS OF AN ADDRESS ITSELF: a TAG as the page holds
// one, and the form that sets an escrow up (components/set-up-escrow.tsx),
// which reads a tag as a person types it. Everything else that was here
// (which group a row is in, what it is called, its terms as marks, what
// its user can do with it) is the wallet's client plugin's, answered
// display-ready for the page and the terminal alike:
// Tokens/client-plugin/src/show.rs, `groups`.
//
// A TAG IS A NUMBER OF 64 BITS (0: none), which a JavaScript number does
// not hold. The plugin's answers are JSON: a tag up to 2^53 - 1 comes as a
// bare number and a larger one as its decimal digits in a string (and
// either is taken back). The page keeps EVERY tag as its decimal digits,
// "0" for none (`tagOf`), compares tags as those texts, and hands one back
// as it came (`tagArg`): nothing in between is a float. HOW A TAG IS
// SHOWN TO A PERSON IS THE PLUGIN'S TO SAY (`tag_name` / `tag_text` of its
// API: a name only at a sub-account of the user's own, else the decimal
// number): the page shows the plugin's words and never reads a number as
// a name itself.
import { nameToNumber } from "../../../../../../external/psio/js/src/compress-name";

/** From here up a trustee gives the kinds of its escrows their meaning. */
export const FIRST_TRUSTEE_KIND = 16;

/** A tag as the page holds one: its decimal digits; "0" is no tag. */
export type Tag = string;

/** No tag. */
export const NO_TAG: Tag = "0";

const U64_MAX = 18446744073709551615n;
const DIGITS = /^(0|[1-9][0-9]{0,19})$/;

/**
 * A tag as the plugin wrote it (a bare number where JavaScript is exact,
 * else its digits in a string), as the page holds it. `undefined`: it is
 * neither (a fraction, a number past 2^53 - 1 that was not written as a
 * string, digits past 64 bits, a leading zero).
 */
export const tagOf = (written: unknown): Tag | undefined => {
    if (typeof written === "bigint")
        return written >= 0n && written <= U64_MAX ? written.toString() : undefined;
    if (typeof written === "number")
        return Number.isSafeInteger(written) && written >= 0
            ? String(written)
            : undefined;
    if (typeof written !== "string" || !DIGITS.test(written)) return undefined;
    return BigInt(written) <= U64_MAX ? written : undefined;
};

/**
 * A tag as it is handed to the plugin: a bare number where JavaScript is
 * exact, else its digits (the plugin's JSON takes either, and a bare
 * number only up to 2^53 - 1).
 */
export const tagArg = (tag: Tag): number | string =>
    BigInt(tag) <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(tag) : tag;

/** What a name that is a tag may be: the plugin's sentence (`NOT_A_NAME`). */
export const NOT_A_NAME =
    "a name here is 1 to 18 lower-case letters, digits and hyphens, starting with a letter, with no two hyphens together (no capitals, spaces or other characters)";
/** A name of the right shape whose code needs more than 64 bits (`NAME_TOO_LONG`). */
export const NAME_TOO_LONG =
    "that name is too long to store: a name is kept in 64 bits, and this one needs more; try a shorter one";

/**
 * A TAG AS A PERSON TYPED IT (the plugin's `typed_tag`): trimmed and put
 * in lower case; nothing is no tag; digits are the tag's number (no
 * leading zero, at most what 64 bits hold); anything else is a name, and
 * the tag is its code. `problem`: why it is neither, in the plugin's words.
 */
export const typedTag = (
    typed: string,
): { tag: Tag; problem?: undefined } | { tag?: undefined; problem: string } => {
    const text = typed.trim().toLowerCase();
    if (text === "") return { tag: NO_TAG };
    if (/^[0-9]+$/.test(text)) {
        const tag = tagOf(text);
        return tag !== undefined
            ? { tag }
            : {
                  problem: `${text} is not a tag's number: a tag is a whole number up to 18446744073709551615, written without leading zeros`,
              };
    }
    const code = nameToNumber(text);
    if (code !== 0n) return { tag: code.toString() };
    const shaped = /^[a-z][a-z0-9-]{0,17}$/.test(text) && !text.includes("--");
    return {
        problem: `a tag is a number or a name: ${shaped ? NAME_TOO_LONG : NOT_A_NAME}`,
    };
};

/**
 * WHAT A FORM SAYS UNDER A TAG'S FIELD, so that nobody types a word and
 * then looks for it in vain. A TAG IS A NUMBER, and that is how it is
 * shown everywhere but at a person's own sub-accounts (the plugin's
 * `tag_name`: many small numbers are some word's code, so an app's
 * number 3 would read as a word). A word typed here is turned into its
 * number; the note says which, before anything is sent. Empty where
 * there is nothing to add: a number is shown as it was typed, and what
 * is neither has its own sentence (`typedTag`).
 */
export const tagNote = (typed: string): string => {
    const text = typed.trim().toLowerCase();
    if (text === "")
        return "A tag is a number. A word typed here is turned into its number, and the escrow is listed by that number.";
    const { tag } = typedTag(text);
    if (tag === undefined || /^[0-9]+$/.test(text)) return "";
    return `${text} is tag ${tag}: the escrow will be listed by that number, not by the word.`;
};
