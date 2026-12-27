// THE MARK "SIGNED OUT OF THE DOCK" ON AN ACCOUNT OF THIS BROWSER'S RECORD, READ WITH NOTHING ELSE OF THE RECORD'S
// MODULE (gofractally/psibase#3409).
//
// The record is device.ts's, and that module brings the plugins, the vault's client and the key code with it. The
// page's first module (last-step.ts), which posts a round's session before anything else of the page runs, has to
// know one thing of the record first: whether the dock signed the round's account out while the tab was away. So the
// record's name and the one reading of the mark are here, in a module that imports the notes and nothing more;
// device.ts keeps the record under this name and reads the mark through this reading (`signedOutHere`).
import { notedSignedOut } from "../left-list";

/** The name this browser's record of accounts is kept under (device.ts). */
export const DEVICE_KEY = "psibase.accounts.v1";

/**
 * Whether `accounts`, a record's list as it is found, has `name` MARKED AS SIGNED OUT OF THE DOCK: an entry of that
 * name whose `signedOut` is `true`. The one reading of the mark. What is no list, or no entry, marks nobody.
 */
export const markedSignedOut = (accounts: unknown, name: string): boolean =>
    Array.isArray(accounts) && accounts.some((entry: unknown) => typeof entry === "object" && entry !== null && (entry as { name?: unknown }).name === name && (entry as { signedOut?: unknown }).signedOut === true);

/** The same of this browser's record as it is kept now, read here: false where there is none, or it cannot be read. */
const markedInRecord = (name: string): boolean => {
    try {
        return markedSignedOut((JSON.parse(window.localStorage.getItem(DEVICE_KEY) ?? "null") as { accounts?: unknown } | null)?.accounts, name);
    } catch {
        return false;
    }
};

/**
 * THE DOCK SIGNED `name` OUT, by either of its two words: the mark in this browser's record, as the record is kept
 * now, or the note of the sign-out where that record could not be written (../left-list.ts `notedSignedOut`). A
 * record that is not there or cannot be read marks nobody. Nothing is written, and the note is left.
 */
export const dockSignedOut = (name: string): boolean => markedInRecord(name) || notedSignedOut(name);
