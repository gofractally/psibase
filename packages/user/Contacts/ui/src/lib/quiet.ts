// CONTACTS' FIELD THAT TAKES AN ACCOUNT'S NAME AND IS NOBODY'S SIGN-IN: who to add. What such a field says to a
// browser is the library's (common-lib `quiet-field.ts`). The other fields here (what the person calls a contact,
// the search) take no account's name: only their words are kept clear of what a password manager reads.
import { type FieldWords, leaveField, quietProps, quietWords } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";

export { leaveField, quietProps };

/** "Add a contact": whose account (its label points at the id). */
export const WHO_WORDS: FieldWords = { example: "alice", id: "contact-who" };
/** What the person calls a contact: the id its label points at. */
export const CALLED_ID = quietWords({ example: "Al", id: "contact-called" }).id as string;
/** The list's search: what it says while empty, and to a screen reader. */
export const FIND = quietWords({ example: "Find a contact…", label: "Find a contact" }) as { example: string; label: string };
