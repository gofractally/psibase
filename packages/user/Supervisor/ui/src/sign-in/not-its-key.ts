// WHAT THE PAGES SAY WHEN WHAT WAS USED DOES NOT CONTROL THE ACCOUNT THAT WAS NAMED: a passkey, or the secret key
// that was typed in a passkey's place on the vault's page (passkey.ts `Unlocked.byKey`: the vault's word of which of
// the two it was).
//
// THE SENTENCE NAMES WHAT WAS USED. "<name> is taken, and this passkey does not control it" was said after a secret
// key too, where no passkey was used and the person has none to look for.
//
//   - the first screen, after a log-in to a name that is an account (main.ts `signIn`): `notItsKeyNotice`
//   - the account step (account.ts `showKeyOffer`), where whoever holds the account's owner key is offered a signing
//     key to install: `keyOfferWords`; and where the account is in use and nothing can be offered: `inUseWords`
//
// A PASSKEY'S SENTENCES ARE WORD FOR WORD WHAT THEY WERE. The key's sentence on the first screen is the one the
// terminal sign-in page has for a typed key that is not the account's (Vault ui cli-login/words.ts `notOpened`). It
// does not say "taken": the person is logging in, not choosing a name.

/** What a passkey's label says of the account it was made for (Vault ui passkey/labels.ts `accountOfUserId`). */
type Labelled = { account: string; here: boolean };

/**
 * THE FIRST SCREEN'S NOTICE. `byKey`: a secret key was typed, and no passkey was used. `labelled`: what the passkey
 * says it was made for, where it says anything. A device offers every passkey it has for the site: where another
 * account's was picked, on this network (`here`), it is said whose it is, so that the right one can be picked. A
 * typed key says nothing of whose it is, and nothing is said of a passkey after one.
 */
export const notItsKeyNotice = (name: string, byKey: boolean, labelled: Labelled | undefined): string =>
    byKey
        ? `That secret key does not open ${name}.`
        : labelled && labelled.here && labelled.account !== name
          ? `That is the passkey for ${labelled.account}. Choose the one named ${name}.`
          : `${name} is taken, and this passkey does not control it.`;

/**
 * THE ACCOUNT STEP'S OFFER to whoever holds the owner key of `name`: the line under "<name> is controlled by another
 * key", and the first of its steps, which says what the file to save holds. THE SIGNING KEY THAT IS OFFERED IS MADE OF
 * WHAT WAS USED (device.ts `signingKeyOffer`: the vault makes the account's keys of what was unlocked, a passkey's
 * secret and a typed key alike, and makes no passkey for it), so both lines name what was used.
 */
export const keyOfferWords = (name: string, byKey: boolean): { lede: string; step1: string } =>
    byKey
        ? {
              lede: `If you hold the owner key of ${name}, you can let this secret key sign for it. The owner key stays where it is and keeps control of the account.`,
              step1: "1. Save this file. It holds only the public signing key this secret key makes for the account.",
          }
        : {
              lede: `If you hold the owner key of ${name}, you can let this passkey sign for it. The owner key stays where it is and keeps control of the account.`,
              step1: "1. Save this file. It holds only this passkey's public signing key for the account.",
          };

/** THE ACCOUNT STEP'S LINE under "<name> is controlled by another key", where nothing is offered: by what was used. */
export const inUseWords = (name: string, byKey: boolean): string => `${name} is in use and this ${byKey ? "secret key" : "passkey"} does not control it.`;
