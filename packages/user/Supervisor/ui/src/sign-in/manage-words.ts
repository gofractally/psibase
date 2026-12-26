// WHAT THE ACCOUNTS SCREEN SAYS OF EVERY ACCOUNT (manage.ts), whatever the account is signed in with: a passkey, or a
// key in its place. These sentences are shown to both, so NEITHER NAMES A PASSKEY. An account that has none was told
// that its keys were "all made by your passkey", and that its other devices get the new key "the next time they sign
// in with your passkey". Nothing is asked here about which kind of account it is: the words are right for each.

/** The line under "Your accounts". */
export const accountsLede = (accounts: number): string => (accounts > 0 ? "Each account has its own keys." : "This browser has no accounts yet.");

/** Said once the key an account's devices sign with was replaced ("Sign out other devices"). */
export const signedOutOthers = (name: string): string => `Other devices can no longer sign as ${name}. They get the new key the next time they sign in.`;
