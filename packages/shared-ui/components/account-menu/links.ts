// The addresses of the network's sign-in pages are spelled in ONE place,
// common-lib's `signInUrls`. These are the account menu's names for them,
// kept so that the menu and the hooks read as they did.
import { signInUrls } from "@psibase/common-lib";

/** Accounts on this browser, their keys, recovery and security. */
export const accountsAndKeysUrl = (): string => signInUrls.manage();

/**
 * Choose which account this app sees, or create one for it. This is also
 * where a visitor signs in; `path` is where they return to in this app.
 */
export const switchAccountUrl = (path?: string): string =>
    signInUrls.connect(path);

/**
 * Switch this app to `account`, one of the accounts it has been entered as
 * before. It is a visit to the sign-in app and not a call from this page
 * (see `signInUrls`).
 */
export const switchToAccountUrl = (account: string, path?: string): string =>
    signInUrls.switchTo(account, path);

/** Leave this app's account and stay as a guest. */
export const logOutUrl = (): string => signInUrls.logOut();

/** The profile editor, which lives in the home app. */
export const profileUrl = (): string => signInUrls.profile();
