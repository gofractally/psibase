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
import { type Opener, signsInBy } from "../opened-by";

/** What the chooser needs of an entry of the device's record. */
export type ChooserEntry = { name: string; signedOut?: boolean } & Opener;

/** `enter`: the app is entered as the account. `log-in`: the account's passkey is asked for first. `log-in-other`: its secret key, in place of the passkey. */
export type ChooserRow = { label: string; how: "enter" | "log-in" | "log-in-other" };

/** Whether the row of `entry`, which logs in, asks for the secret key: by itself for a key account, and the other way round once the link was pressed. */
const asksKey = (entry: ChooserEntry, other: boolean): boolean => (signsInBy(entry) === "key") !== other;

export const chooserRow = (entry: ChooserEntry, other = false): ChooserRow =>
    entry.signedOut !== true
        ? { label: `Continue as ${entry.name}`, how: "enter" }
        : asksKey(entry, other)
          ? { label: `Log in as ${entry.name} with a secret key`, how: "log-in-other" }
          : { label: `Log in as ${entry.name}`, how: "log-in" };

/**
 * THE CHOOSER'S ONE SMALL LINK for the other way: none where no row logs in (nothing would change); "Use a passkey"
 * while every row that logs in asks for the key; "Other options" while any of them asks for the passkey.
 */
export const chooserOther = (entries: readonly ChooserEntry[], other: boolean): { label: string } | undefined => {
    const logIn = entries.filter((entry) => entry.signedOut === true);
    if (!logIn.length) return undefined;
    return { label: logIn.every((entry) => asksKey(entry, other)) ? "Use a passkey" : "Other options" };
};
