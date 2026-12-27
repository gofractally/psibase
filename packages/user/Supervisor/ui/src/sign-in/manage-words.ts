// WHAT THE ACCOUNTS SCREEN SAYS OF EVERY ACCOUNT (manage.ts), whatever the account is signed in with: a passkey, or a
// key in its place. These sentences are shown to both, so NEITHER NAMES A PASSKEY. An account that has none was told
// that its keys were "all made by your passkey", and that its other devices get the new key "the next time they sign
// in with your passkey". Nothing is asked here about which kind of account it is: the words are right for each.
import type { WayBack } from "../opened-by";

/** The line under "Your accounts". */
export const accountsLede = (accounts: number): string => (accounts > 0 ? "Each account has its own keys." : "This browser has no accounts yet.");

/** Said once the key an account's devices sign with was replaced ("Sign out other devices"). */
export const signedOutOthers = (name: string): string => `Other devices can no longer sign as ${name}. They get the new key the next time they sign in.`;

// BEFORE AN OWNER'S ACTION the person confirms on the vault's page, with a passkey or with the account's secret key in
// its place. This page is not told which (the choice is made there, and nothing of it is kept here), so the two
// sentences about it name neither.

/** The title while the person is asked to confirm. */
export const CONFIRM_TITLE = "Confirm it is you";

/** What they confirmed with is not the account's owner. */
export const notTheOwner = (name: string): string => `What you confirmed with does not hold the owner key of ${name}. Whoever holds it makes this change.`;

/**
 * Said once an account was removed from this browser: WHAT BRINGS IT BACK, by what this page does know of how the
 * account was held here. `fromKeyFile`: its signing key was brought in from a key file (device.ts `source:
 * "imported"`), which a passkey can not bring back: the same that is said of it before the press. Any other account:
 * signing in again, with whatever it is signed in with.
 */
export const removedHere = (name: string, fromKeyFile: boolean): string =>
    `${name} is no longer on this browser. ${fromKeyFile ? "Its key file brings it back; your passkey cannot." : "Signing in again brings it back."}`;

/**
 * THE LINK UNDER "The keys of <name> were replaced on another device": it names the log-in it leads to, by the
 * account's way back in on this browser (`by`: device.ts `wayBackHere`; gofractally/psibase#3409). `key-file`: the
 * account's signing key was brought in from a key file, and the log-in that follows opens the form for one and asks
 * for no passkey (main.ts `toKeyFile`). `key`: the account signs in here with its secret key, which that log-in asks
 * for in the passkey's place. Any other account: "its passkey", word for word what the link has said.
 */
export const logInAgainLink = (name: string, by: WayBack): string => `Log in to ${name} with its ${by === "key-file" ? "key file" : by === "key" ? "secret key" : "passkey"}`;
