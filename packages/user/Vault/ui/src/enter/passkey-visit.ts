// THE ENTERING PAGE'S VISIT TO THE PASSKEY PAGE (page.ts `toPasskey`): what it asks for there.
//
// The passkey this account's vault was made with is asked for BY ITS ID the first time; if that led nowhere (the
// account's passkey was replaced since: it was recovered with a new one), any passkey of this site is offered the
// next time (`tried`).
//
// AN ACCOUNT THAT SIGNS IN WITH ITS SECRET KEY (gofractally/psibase#3310, #3314): the key is asked for at once and for
// no passkey first, where the sign-in page says so in this page's own address (`other=1`, from its record of the
// account: Supervisor sign-in/enter.ts `vaultPageAddress`) OR, where nothing was said, where this vault's own record
// says it was last opened with the key (passkey/way-asked.ts). NO ID IS NAMED THEN, nor wherever the vault's record
// says key: the id such a vault is kept under stands in for a passkey's, and a device asked for a passkey of that id
// has none (passkey/named-passkey.ts).
//
// A word that is not the key's is passed on AS IT CAME: `other=0` (the person pressed for a passkey against the
// sender's record) so that the passkey page does not ask by the vault's record after all, and a word that is none of
// ours for the passkey page to refuse, which is where an address is refused.
import { toB64Url } from "../passkey/labels";
import { namedPasskey } from "../passkey/named-passkey";
import { wayAsked } from "../passkey/way-asked";

export const passkeyVisit = (back: string, ask: { record: Parameters<typeof namedPasskey>[0]; tried: boolean; other: string | null }): Record<string, string> => {
    const asked = wayAsked(ask.other, ask.record);
    if (asked === "key") return { do: "get", return: back, other: "1" };
    const known = ask.tried ? undefined : namedPasskey(ask.record, asked);
    return { do: "get", return: back, ...(ask.other !== null ? { other: ask.other } : {}), ...(known ? { credential: toB64Url(known) } : {}) };
};
