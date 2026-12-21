// THE NAME A NEW ACCOUNT IS TO HAVE is typed into a field that takes an account's name and is NOBODY'S SIGN-IN: the
// account is not there yet, and nothing is saved for it. What such a field says to a browser and to a password
// manager is the library's (common-lib `quiet-field.ts`): an example for a placeholder, never a description
// ("Account name" is read as a sign-in's first field, and the manager lays its saved accounts over the page), no
// `name`, and none of a manager's words in its id or in what a screen reader is told. The words are given LAST on
// the field, so that nothing given before undoes them.
//
// (The prompt's own sign-in, "Import an account": the account and its key, is a sign-in's and is not made here.)
import { type FieldWords, leaveField, quietProps } from "@psibase/common-lib";

export { leaveField, quietProps };

/** "Create an account": what it is to be called. A name the rule takes: 8 characters at the least. */
export const CALLED_WORDS = { example: "alice123", id: "handle", label: "What to call it" } as const satisfies FieldWords;
