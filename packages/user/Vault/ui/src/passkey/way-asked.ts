// WHICH OF THE TWO A VISIT TO THE VAULT'S PAGES ASKS FOR FIRST: the account's secret key, or a passkey
// (gofractally/psibase#3310, #3314).
//
// `other` in the page's address is the word of whoever sent the visitor, and it has three values:
//   other=1   the key: the sender's record says the account signs in with its key, or the person pressed for it
//   other=0   a passkey, because the person PRESSED for one against the sender's record (nothing else sends it)
//   absent    nothing was said: THIS VAULT'S OWN RECORD decides (store.ts `byKey`: what last opened the vault)
// Any other value is no word of ours: the address is refused, as a malformed one is.
//
// Either way the other of the two stays one press away on the page.
import { type VaultRecord, opensByKey } from "../store";

export type Asked = "key" | "passkey";
/** What the reader needs of a vault's record; nothing where the account has no vault here. */
export type Marked = Pick<VaultRecord, "byKey"> | undefined;

export const wayAsked = (other: string | null, record: Marked): Asked | undefined =>
    other === "1" ? "key" : other === "0" ? "passkey" : other === null ? (opensByKey(record) ? "key" : "passkey") : undefined;
