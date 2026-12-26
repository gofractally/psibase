// WHICH PASSKEY THIS BROWSER LAST USED (`psibase.has-passkey.v1`, a passkey's id): the first screen greets its holder
// by it, a log-in that names no account asks the device for that passkey, and after a sign-out with no account the
// person is offered to have "this passkey" removed from their password manager (main.ts).
//
// A SECRET KEY TYPED IN A PASSKEY'S PLACE IS NO PASSKEY (gofractally/psibase#3310). The vault gives it an id that
// stands in for one, and that id was noted here as this browser's passkey: a device asked for a passkey of that id
// has none, and there is nothing of it in a password manager to remove. So nothing is noted for what the vault says
// was a key (`byKey`), and a note that names that very id, left before the kind was told, is taken away. A note of a
// real passkey is not touched by a key's use.
export const HAS_PASSKEY_KEY = "psibase.has-passkey.v1";

/** What was just used, as the vault described it (passkey.ts `Unlocked`). */
export type Used = { credentialId: string; byKey: boolean };

export const notePasskeyUsed = (storage: Pick<Storage, "getItem" | "setItem" | "removeItem">, used: Used): void => {
    if (!used.byKey) return storage.setItem(HAS_PASSKEY_KEY, used.credentialId);
    if (storage.getItem(HAS_PASSKEY_KEY) === used.credentialId) storage.removeItem(HAS_PASSKEY_KEY);
};
