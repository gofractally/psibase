// A ROW OF THE CHOOSER ("Choose an account", account.ts): what its button says and what a press on it does.
//
// An account this browser lists and holds a key for is entered: "Continue as <name>". One THE PERSON SIGNED OUT OF
// THE DOCK AS (device.ts `signedOut`) is still listed, and the vault has forgotten its key here: its button says what
// the press is, "Log in as <name>", and the press goes straight to the account's passkey; nothing is typed.

/** What the chooser needs of an entry of the device's record. */
export type ChooserEntry = { name: string; signedOut?: boolean };

/** `enter`: the app is entered as the account. `log-in`: the account's passkey is asked for first. */
export type ChooserRow = { label: string; how: "enter" | "log-in" };

export const chooserRow = (entry: ChooserEntry): ChooserRow => (entry.signedOut === true ? { label: `Log in as ${entry.name}`, how: "log-in" } : { label: `Continue as ${entry.name}`, how: "enter" });
