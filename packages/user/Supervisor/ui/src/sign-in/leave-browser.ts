// AN ACCOUNT LEAVES THIS BROWSER BY A PRESS ON A SIGN-IN PAGE, AND THE VAULT IS TOLD EVERY TIME (2026-12-22: what a
// device keeps between sign-in and sign-out is the account's vault secret; signing out removes it, and the passkey
// is what brings it back). The presses:
//
//   - "Sign out of this browser" (main.ts `signOutEverywhere`), for each account this browser lists;
//   - "Remove from this browser", for one account (manage.ts `remove`).
//
// WHO IS TOLD WHAT. The host's plugins forget the account (`forgetAccount`): that deletes THE KEY THE CHAIN NAMES
// NOW from the key store, and does nothing where the chain cannot be read or names another key than the one kept
// (it was replaced on another device). So the vault is told by the account's name as well (`forgetVaultKey`,
// Vault's `pk/forget-account`), WHATEVER CAME OF THE FIRST: it forgets what it keeps for the account, whichever
// key that is.

export type LeaveDoors = {
    /** The host's plugins forget the account (device.ts `forgetAccount`). Rejects where they could not be asked. */
    forgetAccount(account: string): Promise<unknown>;
    /** The vault forgets what it keeps for the account in this browser (passkey.ts `forgetVaultKey`). */
    forgetVaultKey(account: string): Promise<void>;
};

/** `account` leaves this browser: the host's plugins forget it, and the vault is told, whatever the plugins did. */
export const leaveBrowser = async (account: string, doors: LeaveDoors): Promise<void> => {
    await doors.forgetAccount(account).catch((e) => console.warn(e));
    await doors.forgetVaultKey(account);
};
