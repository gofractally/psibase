// THE ONE DOOR BY WHICH A TEST OPENS A VAULT WITH A WRAP KEY IN ITS HAND (session.ts `openWith`), where it does not go
// the unlock's own road (passkey/ops.ts `openVaultWith`).
//
// An opening is written with a stamp or not at all (store.ts `remember`). So a test that only needs a vault made or
// open hands what an unlock hands: the vault's count of locks, and a stamp. THE COUNT is the vault's as it reads where
// the door is entered, unless the test read it itself (`begun`). THE STAMP is 1 unless the test says another: a number
// of the test's own. A test whose opening is to stand by the account's epoch as the browser keeps it says that epoch
// (`stamp`), which is begun at the clock where the account has none (enter/epoch.ts `presentEpoch`).
//
// The modules are the test's own: most tests load them anew for each browser they stand up.
import type * as Session from "./session";
import type * as Store from "./store";

/** What a test says of the opening it asks for. Whatever it leaves out is false, or none. */
export interface OpenedHow {
    /** The passkey was used just now for the vault's own page. */
    fresh?: boolean;
    /** The passkey was just made for an account that does not exist yet. */
    forNewAccount?: boolean;
    /** Whether a vault a sign-up left here may be started again (none: as `forNewAccount`). */
    startAgain?: boolean;
    /** P, the vault secret from the passkey, where the test has one. */
    derived?: Uint8Array;
    /** What was used was the account's secret key, typed. */
    byKey?: boolean;
    /** The account's epoch the opening is stamped with. */
    stamp?: number;
    /** What the unlock read where it began, where the test read that itself. */
    begun?: Store.Begun;
    /** This is the vault's own unlock, and the passkey passed the test what is held is taken under: a secret held from the vault's backup file is taken. */
    takesHeld?: boolean;
    /**
     * The caller found the passkey to be the account's by the key the chain names: an open vault gives it a wrapper
     * where it opens none, AND WHERE NO VAULT IS KEPT ONE IS MADE WITH IT. A setup that makes an account's first vault
     * says so: an opening that says nothing makes none.
     */
    foundOwn?: boolean;
}

export const openVault = async (session: typeof Session, store: typeof Store, account: string, key: Uint8Array, credentialId: Uint8Array, how: OpenedHow = {}) => {
    const begun = how.begun ?? { locks: store.locksOf(await store.load(await session.idOf(account))) };
    const stamp = how.stamp ?? 1;
    return session.openWith(
        account,
        key,
        credentialId,
        how.fresh ?? false,
        how.forNewAccount ?? false,
        how.startAgain ?? how.forNewAccount ?? false,
        how.derived,
        how.byKey ?? false,
        { ...begun, stamp: () => stamp },
        how.takesHeld ?? false,
        how.foundOwn ?? false,
    );
};
