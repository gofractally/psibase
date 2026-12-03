// A mark that this browser is signed in to an account, which the
// supervisor's frame can see under ANY app's page.
//
// In a browser that keeps a framed origin's storage apart under each
// top-level page (Safari: gofractally/psibase#2376), the supervisor's frame
// under an app's page sees nothing the sign-in pages stored. Cookies are the
// one thing such a browser shares. The sign-in pages set this cookie while
// they know an account; a frame that sees the cookie and does NOT see the
// sign-in pages' own record is in a partition of its own, and asks the
// vault's frame beside it who the app was entered as (supervisor.ts
// `seedFromVault`). In a browser that shares storage the record is seen and
// nothing more is done.
//
// The cookie says "1" and nothing else: no account, no secret. It decides
// nothing: at worst a frame asks the vault's frame once and hears "nobody".

/** The sign-in pages' record of this browser's accounts (sign-in/device.ts). */
const DEVICE_KEY = "psibase.accounts.v1";
const secure = window.location.protocol === "https:";
const NAME = secure ? "__Host-SIGNED" : "SIGNED";
const attributes = `Path=/; SameSite=Strict${secure ? "; Secure" : ""}`;

/** For the sign-in pages: this browser knows an account, or no longer does. */
export const markSigned = (signed: boolean): void => {
    try {
        document.cookie = `${NAME}=1; ${attributes}; Max-Age=${signed ? 400 * 24 * 3600 : 0}`;
    } catch {
        // No cookies here: a frame kept apart will find nobody signed in, as before.
    }
};

/** For a frame: this browser is signed in, and this frame's storage is not the sign-in pages'. */
export const signedButApart = (): boolean => {
    try {
        if (!document.cookie.split(/;\s*/).includes(`${NAME}=1`)) return false;
        return window.localStorage.getItem(DEVICE_KEY) === null;
    } catch {
        return false;
    }
};
