// THE FILES APP'S FIELDS THAT TAKE AN ACCOUNT'S NAME AND ARE NOBODY'S SIGN-IN: whose files to look at, and who may
// read a shared file. What such a field says to a browser is the library's (common-lib `quiet-field.ts`): Safari
// drew its list of saved accounts over the first while its placeholder said "account name".
import { type FieldWords, leaveField, quietProps } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";

export { leaveField, quietProps };

/** The first page's "Or look at an account's files:" (its label points at the id). */
export const LOOK_AT_WORDS: FieldWords = { example: "alice", id: "look-at" };
/** The share sheet's list of who may read. */
export const READERS_WORDS: FieldWords = { example: "bob carol", label: "Who may read, separated by spaces" };
