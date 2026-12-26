// THE ONE PLACE OF THIS PACKAGE THAT TURNS WHAT AN ACCOUNT'S RECORD ANSWERS BESIDE A KEY INTO THE 8 BYTES OF THAT
// KEY'S CLAIM (gofractally/psibase#3275).
//
// A key an auth service has stored for an account (its owner key, the key its devices sign with) is claimed with the
// checker the service holds WITH that key: read from the account's record for the transaction that is signed, never
// a constant of this package and never worked out from the key's type.
//
// THE RECORD'S FORM TODAY: beside each key the auth service's query answers the checker ACCOUNT's name, and a claim's
// 8 bytes are that account's number. NOTHING ELSE IN THE PACKAGE KNOWS THAT: a reader of the record hands on what it
// answered as it came, and a claim takes its 8 bytes from here. Should the record answer in another form, this
// function is what moves, and it alone. (It imports the account codec's source and nothing more: the sign-in pages
// take it with them.)
import { accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";

/**
 * The 8 bytes of the claim of a key an account's record holds, as the number they are, from what the record answered
 * beside that key. Undefined: the record gave no checker there (nothing, or what is no account's name), and NOTHING
 * MAY BE SIGNED for the key: no other checker takes its place.
 */
export const storedChecker = (recorded: unknown): bigint | undefined => (typeof recorded === "string" ? accountNumber(recorded) || undefined : undefined);
