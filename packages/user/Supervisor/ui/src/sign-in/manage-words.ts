// WHAT THE ACCOUNTS SCREEN SAYS OF EVERY ACCOUNT (manage.ts), whatever the account is signed in with: a passkey, or a
// key in its place. These sentences are shown to both, so NEITHER NAMES A PASSKEY. An account that has none was told
// that its keys were "all made by your passkey", and that its other devices get the new key "the next time they sign
// in with your passkey". Nothing is asked here about which kind of account it is: the words are right for each.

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
