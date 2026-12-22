// "NEW ACCOUNT"'S FIELD THAT TAKES AN ACCOUNT'S NAME AND IS NOBODY'S SIGN-IN: what the new account is to be called.
// No account of that name exists yet, and a browser's list of saved sign-ins has nothing to offer for it (Safari's
// iCloud Passwords was drawn over this field: its id, its `name`, its placeholder and its label all said "name").
// What such a field says to a browser is the library's (common-lib `quiet-field.ts`), and the field is left as the
// view changes.
import { type FieldWords, leaveField, quietField } from "../../../../user/CommonApi/common/packages/common-lib/src/quiet-field";

export { leaveField, quietField };

/** What the new account is to be called: an example of one, the id its label points at, and what a screen reader says. */
export const CALLED_WORDS = { example: "myshop12", id: "handle", label: "What to call it" } as const satisfies FieldWords;

/** The id of the list of what it still needs, which the field is described by. */
export const NEEDS_ID = "handle-needs";
