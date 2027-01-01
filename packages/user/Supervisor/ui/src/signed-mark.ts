// A mark that this browser is signed in to an account, which the
// supervisor's frame can see under ANY app's page.
//
// In a browser that keeps a framed origin's storage apart under each
// top-level page (Safari: gofractally/psibase#2376), the supervisor's frame
// under an app's page sees nothing the sign-in pages stored. Cookies are the
// one thing such a browser shares. The sign-in pages set this cookie while
// they know an account; a frame that sees the cookie and does NOT see this
// origin's own pages' mark (below) is in a partition of its own, and asks
// the vault's frame beside it who the app was entered as (supervisor.ts
// `seedFromVault`). In a browser that shares storage the mark is seen and
// nothing more is done.
//
// The cookie says "1" and nothing else: no account, no secret. It decides
// nothing: at worst a frame asks the vault's frame once and hears "nobody".
//
// WHOSE STORAGE A FRAME SEES IS SAID BY A MARK, NOT GUESSED FROM THE RECORD
// (gofractally/psibase#3190). The sign was "the sign-in pages' record is not
// here". But a frame kept apart under the dock's page writes a record of its
// own under that very name (an account that arrives there: arrived-list.ts
// `keepArrival`; an app the dock shows: supervisor.ts `seedFromDock`), and
// from then on took its copy for theirs: it never again asked the vault's
// frame who had come back, its key store named nobody, and the dock's "Sign
// out" after one return left with no account: the vault was told of nobody,
// nothing was noted for the sign-in pages, and the next "Sign in" went on as
// the account that had left, with no passkey. So, as the vault has it for
// its own storage (Vault store.ts `markOwnPage`, `seesOwnPage`): A PAGE OF
// THIS ORIGIN THAT IS OPENED AS A PAGE leaves a mark in the storage it sees,
// and a frame that finds the mark is looking at that same storage. A frame
// never leaves it by itself; the one thing that lets a frame leave it is the
// vault's frame beside it saying that IT is not kept apart (`vaultSaid`: a
// browser that shares storage, in which no page of this origin was opened
// yet). Nothing a frame writes under any other name says anything about it.
//
// WHO SETS AND DELETES THE COOKIE (gofractally/psibase#3415). A DOCUMENT WHOSE
// STORAGE IS NOT THE SIGN-IN PAGES' OWN NEITHER SETS NOR DELETES IT BY A RECORD
// THAT IS ONLY ITS OWN. The record's writers set it while the record lists an
// account and delete it when it lists none (sign-in/device-store.ts `markByRecord`),
// and only where `seesOwnPage` says the record they wrote is the pages': a page
// at the top, or a frame that finds the pages' mark. A frame kept apart writes
// a copy under the record's name (above), and that copy says nothing of what
// the pages know. An app the dock showed after a return (`seedFromDock`, which
// records the choice in a copy that lists no account) deleted the cookie by
// it. In an installed page on an iPhone the start after that made no quiet
// round and rested at the dock's note. (That this line is why is named by
// reading: no walk reads the cookie itself.)
// ONE OTHER WRITER, WHICH ONLY SETS: the frame an account arrives in (arrive.ts;
// arrived-list.ts `record`), kept apart or not. An account that has just
// arrived is known to this browser, whatever storage that frame sees.

/** This origin's own pages' mark, in the storage they see. It says nothing but that it is there. */
const OWN_PAGE = "psibase.own-page.v1";
const secure = window.location.protocol === "https:";
const NAME = secure ? "__Host-SIGNED" : "SIGNED";
const attributes = `Path=/; SameSite=Strict${secure ? "; Secure" : ""}`;

const leaveMark = (): void => {
    try {
        window.localStorage.setItem(OWN_PAGE, "1");
    } catch {
        // No storage here: a frame finds no mark, and asks the vault's frame.
    }
};

/** For a page of this origin that is opened as a page (the top of its tab): its mark. In a frame nothing is written. */
export const markOwnPage = (): void => {
    if (window.top === window) leaveMark();
};

/**
 * For a frame, with what the vault's frame beside it answered to `ks/held`: where that frame says it is NOT kept
 * apart (`partition: false`: it sees the vault's own pages' storage), this browser shares a framed origin's storage
 * with its pages, and this frame's storage is this origin's own pages' too. Any other answer, or none: nothing.
 */
export const vaultSaid = (answer: unknown): void => {
    if (window.top !== window && typeof answer === "object" && answer !== null && (answer as { partition?: unknown }).partition === false) leaveMark();
};

/** Whether the storage this document sees is this origin's own pages': a page's own always, a frame's where it finds their mark. */
export const seesOwnPage = (): boolean => {
    if (window.top === window) return true;
    try {
        return window.localStorage.getItem(OWN_PAGE) !== null;
    } catch {
        return false;
    }
};

/** For the sign-in pages: this browser knows an account, or no longer does. (A page that says it does has left its mark first: no frame sees the cookie of a page whose storage it shares and not the mark.) */
export const markSigned = (signed: boolean): void => {
    if (signed) markOwnPage();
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

/** For a frame: this browser is signed in, and this frame's storage is not the sign-in pages' (`seesOwnPage`: whatever is kept here under their record's name). */
export const signedButApart = (): boolean => signed() && !seesOwnPage();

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
 * WHERE A FRAME NOTES WHAT IT TOOK UP LAST FOR `app`, in its own storage: the account whose keys the vault's frame
 * said were placed last, and the moment they were placed. No key, no token, no secret: an account's name and a time.
 * Written by supervisor.ts alone, at the two places where a frame has the plugins told who the app is entered as
 * from the vault's word: `seedFromVault` (a sign-in taken up under an app's page) and `arrivedAs` (a new account
 * that arrives at the app: the arriving frame IS the taking up, in the same storage the app's frame sees next).
 */
export const takenUpKey = (app: string): string => `psibase.taken-up.v1.${app}`;

/**
 * WHOSE KEYS WERE PLACED LAST for an app, and when, as the vault's frame answered `ks/held` (`held`, as it came):
 * only where that frame says it is kept apart (it keeps grants only there), the FIRST account it names, and the
 * moment it gives (none given: 0, as the vault's frame and the note both have it). Anything else names nobody.
 * The one reading of that answer for what is noted as taken up (`takenUpKey`).
 */
export const placedLast = (held: unknown): { account: string; at: number } | undefined => {
    const said = held as { partition?: unknown; accounts?: unknown; at?: unknown } | null | undefined;
    if (typeof said !== "object" || said === null || said.partition !== true || !Array.isArray(said.accounts)) return undefined;
    const latest = (said.accounts as unknown[]).filter((a): a is string => typeof a === "string")[0];
    return latest ? { account: latest, at: typeof said.at === "number" ? said.at : 0 } : undefined;
};

/** That note as it is stored, for the frame that asks whether anything is left to take up (host/entered-as.ts `nothingLeft`). Null: none, or no storage. Read only. */
export const takenUp = (app: string): string | null => {
    try {
        return window.localStorage.getItem(takenUpKey(app));
    } catch {
        return null;
    }
};
