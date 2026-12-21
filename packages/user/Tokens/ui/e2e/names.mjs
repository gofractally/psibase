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
const made = (prefix, hashed) => {
    for (let i = 0; i < 10000; i++) {
        const name = prefix + letters(6);
        if (isHashed(name) === hashed) return name;
    }
    throw new Error(`no ${hashed ? "hashed" : "readable"} name was found under ${prefix} in 10000 tries`);
};
/** `prefix` and six random letters whose number reads back as the name. */
export const readableName = (prefix) => made(prefix, false);
/** `prefix` and six random letters whose number is a hash: on purpose. */
export const hashedName = (prefix) => made(prefix, true);
/** One line for a script's output: the name and what kind it is. */
export const kindOf = (name) => (isHashed(name) ? `${name} is HASHED (its number reads ${numberText(name)})` : `${name} is readable`);
