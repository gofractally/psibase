// AN ACCOUNT LEAVES THIS BROWSER BY A PRESS ON A SIGN-IN PAGE, AND THE VAULT IS TOLD EVERY TIME (2026-12-22: what a
// device keeps between sign-in and sign-out is the account's vault secret; signing out removes it, and the passkey
// is what brings it back). The three presses:
//
//   - "Sign out of this browser" (main.ts `signOutEverywhere`), for each account this browser lists;
//   - "Remove from this browser", for one account (manage.ts `remove`);
//   - "Log out" of the dock where the supervisor's frame under the dock's page could not do it (main.ts,
//     `intent=guest`): the dock's log-out is the person's sign-out (host/sign-out.ts), any other app's is not.
//
// WHO IS TOLD WHAT. The host's plugins forget the account (`forgetAccount`): that deletes THE KEY THE CHAIN NAMES
// NOW from the key store, and does nothing where the chain cannot be read or names another key than the one kept
// (it was replaced on another device). So the vault is told by the account's name as well (`forgetVaultKey`,
// Vault's `pk/forget-account`), WHATEVER CAME OF THE FIRST: it forgets what it keeps for the account, whichever
// key that is.
import { isAccountName } from "../../../../../shared-ui/lib/account-form.ts";
import { DOCK_APP } from "../host/origin";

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

/**
 * THE ACCOUNT THAT LEAVES THIS BROWSER WHEN `app` IS LOGGED OUT ON THIS PAGE: for the dock, the account the page
 * knows it is open as (`who`: device.ts `accountFor`); nobody for any other app (its "Log out" leaves that app, not
 * the person), and nobody where the page does not know who (no name, or the empty one of a guest): it never guesses.
 */
export const leavesWithApp = (app: string, who: string | undefined): string | undefined =>
    app === DOCK_APP && who !== undefined && isAccountName(who) ? who : undefined;

export type AppLogOutDoors = {
    /** The page's key store's part for the app (device.ts `logoutFor`). */
    logout(app: string): Promise<unknown>;
    /** The app's host drops its session cookie (host/sign-out.ts `dropHostSession`). */
    drop(app: string): Promise<unknown>;
    /** The page's record says the visitor left the app (device.ts `rememberChoice`). */
    left(app: string): void;
    /** The vault forgets what it keeps for the account in this browser (passkey.ts `forgetVaultKey`). */
    forgetVaultKey(account: string): Promise<void>;
};

/**
 * The visitor pressed "Log out" for `app` on this page, which knows it open as `who`. Each part is tried, whatever
 * came of the one before; the vault is told last, and only for the dock's account (`leavesWithApp`).
 */
export const logOutOfApp = async (app: string, who: string | undefined, doors: AppLogOutDoors): Promise<void> => {
    await doors.logout(app).catch((e) => console.warn(e));
    await doors.drop(app).catch((e) => console.warn(e));
    doors.left(app);
    const leaving = leavesWithApp(app, who);
    if (leaving !== undefined) await doors.forgetVaultKey(leaving);
};

/** What the page says a "Log out" of `app` (shown as `at`) does, before the press. */
export const logOutWords = (app: string, at: string, who: string | undefined): string => {
    const leaving = leavesWithApp(app, who);
    if (leaving !== undefined) return `${at} is open as ${leaving} in this browser. Signing out ends that, and ${leaving}'s keys leave this browser: your passkey brings them back.`;
    return who
        ? `${at} is open as ${who} in this browser. Logging out ends that; your account stays on this browser, and other apps are not affected.`
        : `Logging out ends what ${at} holds of your account in this browser. Other apps are not affected.`;
};
