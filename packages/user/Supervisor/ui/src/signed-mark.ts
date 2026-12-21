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

/** For a frame: this browser is signed in (the cookie's word). */
export const signed = (): boolean => {
    try {
        return document.cookie.split(/;\s*/).includes(`${NAME}=1`);
    } catch {
        return false;
    }
};

/** For a frame: this browser is signed in, and this frame's storage is not the sign-in pages'. */
export const signedButApart = (): boolean => {
    try {
        return signed() && window.localStorage.getItem(DEVICE_KEY) === null;
    } catch {
        return false;
    }
};

/**
 * WHETHER A FRAME ASKS THE VAULT'S FRAME BESIDE IT WHO AN APP WAS ENTERED AS (supervisor.ts `seedFromVault`), in a
 * signed-in browser. `apart`: `signedButApart()`. Seeing the sign-in pages' record does not prove that this frame
 * has their DATABASES too: a browser may share this origin's localStorage among the pages of one site and still keep
 * its databases apart under each top-level page (WebKit, on a network whose hosts are one site). There the record is
 * seen and the plugins' rows are not. That state is known by its one sign: the sign-in pages' record names an
 * account for the app (`device`), and the plugins here DO NOT SAY THAT ACCOUNT (`plugins`): they say nobody (a new
 * account that arrived by an invite's link: its keys were placed for the app by a round of the sign-in page, which
 * recorded the account, and the plugins under the app were never told), or THEY STILL SAY AN EARLIER ACCOUNT (a
 * second account made in the same browser: the sign-in page's round recorded it and placed its keys, and the
 * plugins under the app went on naming the first, so that the app's pages asked "continue as" twice). The vault's
 * frame is then asked, as where the frame is plainly apart; where storage is shared after all it answers that it
 * keeps no grants, and nothing follows. Whether what it names is followed is `seedFromVault`'s own rule (keys
 * placed since this frame last took a sign-in up).
 */
export const asksVault = (apart: boolean, device: string | undefined, plugins: string | undefined): boolean => apart || (!!device && (plugins || "") !== device);

/**
 * WHETHER THE HOST-ONLY FRAME HAS A SIGN-IN TAKEN UP BEFORE IT ANSWERS WHO AN APP IS ENTERED AS (host-entry.ts
 * `seed`): where it is kept apart from the sign-in pages (`apart`), or where the key store's record is behind the
 * sign-in pages' (`behind`: host/entered-as.ts). Elsewhere the legacy path is not loaded for it.
 */
export const takesUp = (apart: boolean, behind: boolean | undefined): boolean => apart || behind === true;

/**
 * WHERE A FRAME NOTES WHAT IT TOOK UP LAST FOR `app`, in its own storage (supervisor.ts `seedFromVault`, which alone
 * writes it): the account whose keys the vault's frame said were placed last, and the moment they were placed. No
 * key, no token, no secret: an account's name and a time.
 */
export const takenUpKey = (app: string): string => `psibase.taken-up.v1.${app}`;

/** That note as it is stored, for the frame that asks whether anything is left to take up (host/entered-as.ts `nothingLeft`). Null: none, or no storage. Read only. */
export const takenUp = (app: string): string | null => {
    try {
        return window.localStorage.getItem(takenUpKey(app));
    } catch {
        return null;
    }
};
