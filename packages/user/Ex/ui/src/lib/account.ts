// AN ACCOUNT IS A NUMBER (long account names, gofractally/psibase#2608).
//
// A name the coding does not hold is hashed: the text of its number is `#` and 13 characters, another text of the
// same account. The page is told who is signed in as text. What it holds open for a person it keys by the account's
// NUMBER, so that the same account said by its other text is the same person; the text itself is for showing only.
import { accountNumberFromString } from "../../../../../shared-ui/lib/account-codec";

/** The account `text` names, as its number in decimal: what a person's queries are keyed by. Nobody: "". */
export const accountKey = (text: string | null): string => (text ? accountNumberFromString(text).toString() : "");
