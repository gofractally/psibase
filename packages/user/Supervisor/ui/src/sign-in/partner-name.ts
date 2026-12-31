// WHAT AN ACCOUNT'S RECOVERY PARTNER IS CALLED IN A SENTENCE (manage.ts).
//
// The partner is the key service's text, and the network's sign-up service names itself in its own `/status`: two
// texts from two places. A service that holds an account as its number writes a name with no short number as `#` and
// thirteen letters, so whether the two are one account is asked BY NUMBER (device.ts `sameAccount`), never as text
// (gofractally/psibase#2718).
import { sameAccount } from "./device";

type Said = string | null | undefined;

/**
 * "none" where the account has no partner; the network's sign-up service (`sponsor`) is said to be that. The partner
 * is called what the key service calls it: no spelling is looked up here.
 */
export const partnerNameFor = (partner: Said, sponsor: Said): string =>
    !partner ? "none" : sameAccount(partner, sponsor) ? `${partner} (this network's sign-up service)` : partner;
