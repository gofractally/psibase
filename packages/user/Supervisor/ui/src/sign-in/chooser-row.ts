// A ROW OF THE CHOOSER ("Choose an account", account.ts): what its button says and what a press on it does.
//
// An account this browser lists and holds a key for is entered: "Continue as <name>". One THE PERSON SIGNED OUT OF
// THE DOCK AS (device.ts `signedOut`) is still listed, and the vault has forgotten its key here: its button says what
// the press is, "Log in as <name>", and the press goes straight to the account's passkey; nothing is typed.
//
// ANOTHER WAY THAN THE PASSKEY (`other`: the person pressed the chooser's small "Other options"): the same rows then
// say "Log in as <name> with a secret key", and a press on one goes to the vault's page for the key in place of the
// passkey (passkey.ts `chooseOtherWay`), as "Other options" under the first screen's "Log in" does for a name typed
// there. The link is offered only where there is such a row, and then reads the way back. An account that is
// entered without logging in ("Continue as") is the same either way.

/** What the chooser needs of an entry of the device's record. */
export type ChooserEntry = { name: string; signedOut?: boolean };

/** `enter`: the app is entered as the account. `log-in`: the account's passkey is asked for first. `log-in-other`: its secret key, in place of the passkey. */
export type ChooserRow = { label: string; how: "enter" | "log-in" | "log-in-other" };

export const chooserRow = (entry: ChooserEntry, other = false): ChooserRow =>
    entry.signedOut !== true
        ? { label: `Continue as ${entry.name}`, how: "enter" }
        : other
          ? { label: `Log in as ${entry.name} with a secret key`, how: "log-in-other" }
          : { label: `Log in as ${entry.name}`, how: "log-in" };

/**
 * THE CHOOSER'S ONE SMALL LINK for the other way: none where no row logs in (nothing would change); "Other options"
 * while the rows ask for the passkey; the way back while they ask for the key.
 */
export const chooserOther = (entries: readonly ChooserEntry[], other: boolean): { label: string } | undefined =>
    !entries.some((entry) => entry.signedOut === true) ? undefined : { label: other ? "Use a passkey" : "Other options" };
