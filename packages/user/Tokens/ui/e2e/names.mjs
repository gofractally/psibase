// THE KIND OF AN ACCOUNT'S NAME, for the browser scripts (gofractally/psibase#2608).
//
// An account's number keeps its name readable only where the name's
// compressed form fits; any other name is HASHED: its number reads back as
// `#` and thirteen letters, never as the name, and only the Accounts service
// knows its spelling. Which of the two a name is depends on its letters, not
// on its length: of two nine-letter names one may be readable and the other
// hashed. A script that makes names at random therefore says which kind it
// wants, and a name it is given is told its kind in the script's first lines.
//
// The coder is the tree's own (packages/shared-ui/lib/account-codec.ts, which
// the pages use): node runs a .ts file whose types can be erased as it is
// (22.18 or later).
import { accountName, accountNumber } from "../../../../shared-ui/lib/account-codec.ts";

/** Whether the account's number is a hash of `name` (the top bit of the number says so). */
export const isHashed = (name) => accountNumber(name) >= 1n << 63n;
/** The text of the account's NUMBER: the name itself where it is readable, `#...` where it is hashed. */
export const numberText = (name) => accountName(accountNumber(name));
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const made = (prefix, hashed, end) => {
    for (let i = 0; i < 10000; i++) {
        const name = prefix + letters(6) + end;
        if (isHashed(name) === hashed) return name;
    }
    throw new Error(`no ${hashed ? "hashed" : "readable"} name was found under ${prefix} in 10000 tries`);
};
/**
 * `prefix`, six random letters and `end`, whose number reads back as the name. (`end`: what a script's names end
 * with, a digit where the name has to be one anybody may take: the kind is the whole name's.)
 */
export const readableName = (prefix, end = "") => made(prefix, false, end);
/** `prefix`, six random letters and `end`, whose number is a hash: on purpose. */
export const hashedName = (prefix, end = "") => made(prefix, true, end);
/**
 * THE KIND A SCRIPT'S NAMES ARE DRAWN OF, AS ITS CALLER ASKS: `NAMES=hashed` in the environment draws every name
 * with no short number, on purpose (what the sign-in does with such an account: gofractally/psibase#2718); nothing,
 * or `NAMES=readable`, draws names their numbers spell. Anything else is refused: a switch misspelt is not the
 * default. Returns the one of `readableName` and `hashedName` to draw with.
 */
export const drawnAs = (kind = process.env.NAMES) => {
    if (kind === undefined || kind === "" || kind === "readable") return readableName;
    if (kind === "hashed") return hashedName;
    throw new Error(`NAMES=${kind}: "hashed" or "readable"`);
};
/** One line for a script's output: the name and what kind it is. */
export const kindOf = (name) => (isHashed(name) ? `${name} is HASHED (its number reads ${numberText(name)})` : `${name} is readable`);
