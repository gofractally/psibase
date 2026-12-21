// THE PERSON'S ROWS AS THEY WERE ANSWERED (balances, margin accounts): a list, or that it could not be read.
// "Could not be read" is never "nothing there": a view takes the rows from here and asks here whether it has them.
import type { Unread } from "../hooks";

/** The rows of an answer. None where there is no answer yet and where it could not be read: ask `unreadOf` before saying "none". */
export const readRows = <T>(answer: T[] | Unread | undefined): T[] => (Array.isArray(answer) ? answer : []);
/** The words of whoever failed the read, where the list could not be read (for "Details" alone; they may be empty); null: it was read, or is not answered yet. */
export const unreadOf = (answer: readonly unknown[] | Unread | undefined): string | null => (answer !== undefined && !Array.isArray(answer) ? (answer as Unread).unread : null);
