// AN ACCOUNT IS ITS NUMBER. The plugin words an account as its number's own
// text: the name itself where the number keeps it readable, `#` and thirteen
// letters where the name is hashed. Who is signed in comes to the page as
// the name that was typed. So two texts are never compared as texts.
import { accountNumberFromString } from "@shared/lib/account-codec";

/**
 * Whether two account texts name one account. (Texts that differ are one account only where one of them is the `#`
 * text of a number: a spelling is one account's alone.)
 */
export const sameAccount = (a: string, b: string): boolean => {
    if (a === b) return true;
    if (!a.startsWith("#") && !b.startsWith("#")) return false;
    const number = accountNumberFromString(a);
    return number !== 0n && number === accountNumberFromString(b);
};
