// WHAT THE FIRST SCREEN SAYS OF A PASSKEY THAT DID NOT OPEN THE ACCOUNT THE PERSON NAMED (main.ts `signIn`: the
// name is an account, and the keys this passkey derives are not its).
//
// A passkey says which account it was made for, and on which chain (its label: the Vault's passkey/labels.ts
// `accountOfUserId`). THE LABEL IS NEVER THE TEST OF WHOSE AN ACCOUNT IS: that was made against the chain, and it
// failed, before any of this is said. The label only helps to say WHICH passkey was picked:
//
//   - made for THIS name, on THIS chain, at sign-up (`ownPasskeyOfName`): the account's keys were changed since, or
//     the name went to somebody else. It can never open the account again, and main.ts tells the password manager
//     to remove it (with the account's record in hand) and says so itself.
//   - made for THIS name on ANOTHER chain: a passkey of the network that was at this address before. It is said as
//     that. IT IS NEVER REMOVED AND NEVER CALLED USELESS HERE: a passkey carried over from the network before keeps
//     its old label and may be the very one that opens another account on this one.
//   - made for ANOTHER name on this chain: the wrong one was picked from the device's list; said, with both names.
//   - anything else (no label, a label that does not parse, another name on another chain): the plain sentence.
//
// THE PASSWORD'S SENTENCE COMES BEFORE ALL OF THESE (main.ts), for a passkey that needs its password: a passkey
// carried over from the network before may be the one that made this very name here, its label still names the old
// chain, and with a wrong password the true sentence is the password's.

/**
 * What a passkey's label says (the Vault's `accountOfUserId`): the account it was made for, and whether the chain it
 * names is this one (`here`). Undefined: it has none that parses.
 */
export type Labelled = { account: string; here: boolean } | undefined;

/** The passkey that was made for this very name at sign-up (`own`), on this chain: the one main.ts has removed. Never a passkey of another chain. */
export const ownPasskeyOfName = (name: string, labelled: (NonNullable<Labelled> & { own: boolean }) | undefined): boolean =>
    !!labelled && labelled.here && labelled.own && labelled.account === name;

/**
 * The sentence, for a passkey that is not `ownPasskeyOfName` (main.ts says that one's, which depends on the removal).
 * Its inputs are the name, what the label says, and whether the label's chain is this one: nothing else.
 */
export const notOpenedNotice = (name: string, labelled: Labelled): string =>
    labelled && !labelled.here && labelled.account === name
        ? `That passkey was made for ${name} on the network that was at this address before; it does not open ${name} on this one. If you have a newer passkey for ${name}, choose that one.`
        : labelled && labelled.here && labelled.account !== name
          ? `That is the passkey for ${labelled.account}. Choose the one named ${name}.`
          : `${name} is taken, and this passkey does not control it.`;
