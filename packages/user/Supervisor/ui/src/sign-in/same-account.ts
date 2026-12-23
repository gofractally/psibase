// ONE ACCOUNT, WRITTEN TWO WAYS (gofractally/psibase#2718).
//
// An account is a number. Most names are spelled by their number, and a service that says an account says its
// name. A name with NO SHORT NUMBER has a hash for one: a service that holds the account as its number then writes
// `#` and thirteen letters, never the name a person typed (packages/shared-ui/lib/account-codec.ts). The sign-in
// pages hold texts of both kinds side by side: the name typed into a field, and what the sign-up service
// (`/status`: who it sponsors, whose recovery it has just granted) and the key service (an account's recovery
// partner) answer. Compared as text, a long-named account was never the one a grant was for, and the page that
// had just been granted its recovery asked for the provider sign-in again.
//
// So two texts that are to say ONE account are compared here, by the number each says.
import { accountNumberFromString } from "../../../../../shared-ui/lib/account-codec.ts";

type Said = string | null | undefined;

/**
 * Whether `a` and `b` say the same account: both given, and both read by the tree's codec (a name, or the `#` text
 * of a number that has no spelling) as the SAME number. A text that says no account is the same as nothing, itself
 * included: nothing given, twice, is not an account held in common.
 */
export const sameAccount = (a: Said, b: Said): boolean => {
    if (!a || !b) return false;
    const number = accountNumberFromString(a);
    return number !== 0n && number === accountNumberFromString(b);
};

/**
 * What an account's recovery partner is called in a sentence: "none" where it has none, and the network's sign-up
 * service (`sponsor`, as that service names itself) is said to be that. The text is the one the key service gave:
 * for a partner whose name has no short number that is the text of its number, and no spelling is looked up here.
 */
export const partnerNameFor = (partner: Said, sponsor: Said): string =>
    !partner ? "none" : sameAccount(partner, sponsor) ? `${partner} (this network's sign-up service)` : partner;
