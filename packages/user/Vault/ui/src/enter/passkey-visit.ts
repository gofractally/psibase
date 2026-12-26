// THE ENTERING PAGE'S VISIT TO THE PASSKEY PAGE (page.ts `toPasskey`): what it asks for there.
//
// The passkey this account's vault was made with is asked for BY ITS ID the first time; if that led nowhere (the
// account's passkey was replaced since: it was recovered with a new one), any passkey of this site is offered the
// next time (`tried`).
//
// AN ACCOUNT THAT SIGNS IN WITH ITS SECRET KEY (gofractally/psibase#3310): the sign-in page says so in this page's own
// address (`other=1`, from its record of the account: Supervisor sign-in/enter.ts `vaultPageAddress`), and the word
// goes on to the passkey page, which asks for the key at once and for no passkey first (passkey/page.ts `obtain`).
// NO ID IS NAMED THEN: the id this vault was made with stands in for a passkey's (passkey/secret-key.ts `standInId`),
// and a device asked for a passkey of that id has none. The vault's own record does not say which kind its id is,
// and nothing is kept to say it: the word is the sender's.
import { toB64Url } from "../passkey/labels";

export const passkeyVisit = (back: string, ask: { known?: Uint8Array; tried: boolean; other: boolean }): Record<string, string> => ({
    do: "get",
    return: back,
    ...(ask.other ? { other: "1" } : ask.known && !ask.tried ? { credential: toB64Url(ask.known) } : {}),
});
