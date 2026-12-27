// A ROW OF THE CHOOSER ("Choose an account", account.ts): what its button says and what a press on it does.
//
// An account this browser lists and holds a key for is entered: "Continue as <name>". One THE PERSON SIGNED OUT OF
// THE DOCK AS (device.ts `signedOut`) is still listed, and the vault has forgotten its key here: its button says what
// the press is, "Log in as <name>", and the press goes straight to the account's passkey; nothing is typed.
//
// AN ACCOUNT THAT SIGNS IN HERE WITH ITS SECRET KEY (../opened-by.ts: it was opened here with the key typed in a
// passkey's place) has no passkey this browser knows: its row says "Log in as <name> with a secret key", and the
// press goes to the vault's page for the key, with no passkey asked for first (gofractally/psibase#3310).
//
// THE OTHER WAY (`other`: the person pressed the chooser's small link): every row that logs in then asks for the
// other of the two than it asks by itself. A passkey account's row says "Log in as <name> with a secret key", and a
// press on it goes to the vault's page for the key in place of the passkey (passkey.ts `chooseOtherWay`), as "Other
// options" under the first screen's "Log in" does for a name typed there; a key account's row says "Log in as
// <name>", and asks for a passkey. The link is offered only where a row logs in. It reads "Use a passkey" while every
// such row asks for the key, and "Other options" otherwise. An account that is entered without logging in ("Continue
// as") is the same either way.
//
// AN ACCOUNT WHOSE KEY WAS BROUGHT IN FROM A KEY FILE (device.ts `source: "imported"`; gofractally/psibase#3409) has
// neither: no passkey, and no secret key that makes its keys. Signed out of the dock, its row says "Log in as <name>
// with a key file", and the press opens the accounts' own form for a key file with the name filled in (account.ts
// `showImport`): nothing is asked for by itself, and no passkey at all. The small link changes nothing of it, and is
// not offered for it.
import { type Opener, signsInBy } from "../opened-by";

/** What the chooser needs of an entry of the device's record. */
export type ChooserEntry = { name: string; signedOut?: boolean; source?: "imported" } & Opener;

/**
 * `enter`: the app is entered as the account. `log-in`: the account's passkey is asked for first. `log-in-other`: its
 * secret key, in place of the passkey. `log-in-key-file`: the form for its key file is opened, and nothing is asked.
 */
export type ChooserRow = { label: string; how: "enter" | "log-in" | "log-in-other" | "log-in-key-file" };

/** Whether the row of `entry`, which logs in, asks for the secret key: by itself for a key account, and the other way round once the link was pressed. */
const asksKey = (entry: ChooserEntry, other: boolean): boolean => (signsInBy(entry) === "key") !== other;

/** Whether the key this browser keeps for `entry` was brought in from a key file: whatever id is noted beside it, the file is its way back in. */
const fromKeyFile = (entry: ChooserEntry): boolean => entry.source === "imported";

export const chooserRow = (entry: ChooserEntry, other = false): ChooserRow =>
    entry.signedOut !== true
        ? { label: `Continue as ${entry.name}`, how: "enter" }
        : fromKeyFile(entry)
          ? { label: `Log in as ${entry.name} with a key file`, how: "log-in-key-file" }
          : asksKey(entry, other)
            ? { label: `Log in as ${entry.name} with a secret key`, how: "log-in-other" }
            : { label: `Log in as ${entry.name}`, how: "log-in" };

/**
 * THE CHOOSER'S ONE SMALL LINK for the other way: none where no row logs in with a passkey or a secret key (nothing
 * would change: a key-file account's row is the same either way); "Use a passkey" while every such row asks for the
 * key; "Other options" while any of them asks for the passkey.
 */
export const chooserOther = (entries: readonly ChooserEntry[], other: boolean): { label: string } | undefined => {
    const logIn = entries.filter((entry) => entry.signedOut === true && !fromKeyFile(entry));
    if (!logIn.length) return undefined;
    return { label: logIn.every((entry) => asksKey(entry, other)) ? "Use a passkey" : "Other options" };
};

/** Where a press of a row goes (account.ts `rowDoors`). */
export type RowDoors = {
    /** The app is entered as the account. */
    enter(name: string): void;
    /** The account's log-in: with its passkey, or (`other`) with its secret key in the passkey's place. */
    logIn(name: string, other: boolean): void;
    /** The form for the account's key file, with its name filled in. */
    keyFile(name: string): void;
};

/** A PRESS OF `row`, which is `name`'s: the one door the row says, and no other. */
export const pressRow = (row: ChooserRow, name: string, doors: RowDoors): void => {
    if (row.how === "enter") return doors.enter(name);
    if (row.how === "log-in-key-file") return doors.keyFile(name);
    return doors.logIn(name, row.how === "log-in-other");
};
