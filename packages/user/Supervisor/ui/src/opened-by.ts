// HOW AN ACCOUNT WAS OPENED IN THIS BROWSER: with a passkey, or with its secret key typed in a passkey's place
// (gofractally/psibase#3310).
//
// This browser's record of an account (sign-in/device.ts `DeviceEntry`) names what opened it here by an id
// (`credentialId`). The vault gives a typed secret key an id too, which stands in for a passkey's wherever one is
// named (Vault passkey/secret-key.ts `standInId`). AN ID ALONE DOES NOT SAY WHICH KIND IT IS: a stand-in was taken
// for a passkey's, the device was asked for a passkey of that id, and no device has one. So the kind is kept WITH the
// id: ONE MARK, `byKey`, with one writer and one reader.
//
//   - THE ONE WRITER, `openedBy`. Every place that notes what opened an account writes through it: an account that
//     arrives from a sign-up on the vault's page (arrived-list.ts `record`), and one that a sign-in page signed in to
//     (sign-in/device.ts `noteCredential`; `rememberOnDevice` carries both on). The id and the mark are written
//     together, so a passkey that later opens the same account here takes the mark away by being noted.
//   - THE ONE READER, `signsInBy`: "this account signs in here with its key".
//
// THE KIND IS THE VAULT'S WORD AND NOTHING ELSE: what it says of what was just used (Vault passkey/wire.ts
// `Described.byKey`), or of the account that arrived (Vault passkey/own-login.ts). Never the chain's, which holds
// keys and says nothing of passkeys; never the look of an id. A record written before the kind was told (an id, no
// mark) reads as a passkey's until the vault says otherwise: at the account's next sign-in with its key.
//
// No imports: the arriving frame loads this too.

/** What a record says of what opened its account here. */
export interface Opener {
    /** Base64url id of what opened the account here: a passkey's own, or (`byKey`) what stands in for one. */
    credentialId?: string;
    /** THE MARK: the id is no passkey's. The account's secret key was typed, and that is how it signs in here. */
    byKey?: true;
}

/** `entry` as opened here by what has this id. `byKey`: the vault said the id stands in for a typed secret key. */
export const openedBy = <E extends object>(entry: E, credentialId: string, byKey: boolean): E & Opener => {
    const { credentialId: _id, byKey: _kind, ...rest } = entry as E & Opener;
    return { ...rest, ...(credentialId ? { credentialId } : {}), ...(byKey ? { byKey: true } : {}) } as E & Opener;
};

/** `key`: it signs in here with its secret key. `passkey`: this browser knows a passkey of it. `unknown`: neither is known here. */
export type SignsInBy = "key" | "passkey" | "unknown";

/** How the account of `entry` signs in on this browser; `unknown` for an account that is not listed. */
export const signsInBy = (entry: Opener | undefined): SignsInBy => (entry?.byKey === true ? "key" : entry?.credentialId ? "passkey" : "unknown");

/**
 * THE WAY BACK IN TO AN ACCOUNT ON THIS BROWSER (gofractally/psibase#3409): how it signs in here, or `key-file`: the
 * key this browser keeps for it was BROUGHT IN from a key file (sign-in/device.ts `source: "imported"`), and neither
 * a passkey nor a secret key typed in one's place makes that key again. That is a fact of the whole entry, not of
 * what opened it, so it is read where the entry is: sign-in/device.ts `wayBackHere`. `signsInBy` answers as it did.
 */
export type WayBack = SignsInBy | "key-file";
