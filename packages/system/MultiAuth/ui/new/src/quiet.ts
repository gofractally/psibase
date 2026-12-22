// "NEW SHARED ACCOUNT"'S FIELDS THAT TAKE AN ACCOUNT'S NAME AND ARE NOBODY'S SIGN-IN: what the new account is to be
// called (no account of that name exists yet) and somebody to add to it (somebody else's name). A browser's list of
// saved sign-ins has nothing to offer for either. What such a field says to a browser is the library's (common-lib
// `quiet-field.ts`), and the field is left as the view changes.
import { type FieldWords, leaveField, quietField } from "../../../../../user/CommonApi/common/packages/common-lib/src/quiet-field";

export { leaveField, quietField };

/** What the new account is to be called: an example of one, the id its label points at, and what a screen reader says. */
export const CALLED_WORDS = { example: "ourteam12", id: "handle", label: "What to call it" } as const satisfies FieldWords;

/** The id of the list of what it still needs, which the field is described by. */
export const NEEDS_ID = "handle-needs";

/** Somebody to add to it: an example of somebody, the id its label points at, and what a screen reader says. */
export const PERSON_WORDS = { example: "bob", id: "add-person", label: "Add a person" } as const satisfies FieldWords;
