// WHAT THE PAGE STILL SAYS OF AN ADDRESS ITSELF: a TAG as the page holds
// one, and the form that sets an escrow up (components/set-up-escrow.tsx),
// which reads a tag as a person types it: a number, never a word. Everything else that was here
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

/**
 * What a form says of a WORD typed as a tag: the plugin's sentence
 * (`TAG_IS_NOT_A_WORD` of its API, the same words). A tag is a name only
 * at a person's own sub-accounts, and no form of the page types one of
 * those by its tag: the plugin's own forms do.
 */
export const TAG_IS_NOT_A_WORD =
    "A tag here is a number. A word is only the name of one of your own sub-accounts.";

/**
 * A TAG AS A PERSON TYPED IT where the address is not a sub-account of
 * their own (the plugin's `typed_tag` there): trimmed; nothing is no tag;
 * digits are the tag's number (no leading zero, at most what 64 bits
 * hold). A WORD IS REFUSED (`TAG_IS_NOT_A_WORD`): it is never turned into
 * the number it would be the code of. `problem`: why, in the plugin's
 * words.
 */
export const typedTag = (
    typed: string,
): { tag: Tag; problem?: undefined } | { tag?: undefined; problem: string } => {
    const text = typed.trim();
    if (text === "") return { tag: NO_TAG };
    if (!/^[0-9]+$/.test(text)) return { problem: TAG_IS_NOT_A_WORD };
    const tag = tagOf(text);
    return tag !== undefined
        ? { tag }
        : {
              problem: `${text} is not a tag's number: a tag is a whole number up to 18446744073709551615, written without leading zeros.`,
          };
};

/** What a form says under a tag's field, before anything is typed. */
export const TAG_NOTE = "A tag is a number.";
