// AN APP THAT SENDS THE VISITOR STRAIGHT BACK, AND WHAT THIS PAGE ENDS FOR IT
// (gofractally/psibase#2326, gofractally/psibase#3237).
//
// This page sent the visitor into an app, and a few seconds later the same
// tab is here again for the same app: the app's host did not take the login
// it was given. While the node honours this browser's own session a passkey
// would prove nothing new, so none is asked for. The page tries once more by
// itself, with a login made now: the one kept for the app may be one the
// node no longer takes. A login is only made anew once the kept one is given
// up (host:login hands a kept one on), so that try ENDS THE APP'S SESSION
// FIRST.
//
// But "here again within a few seconds" is all the page knows, and AN
// ADDRESS IS NOT THE PERSON'S WORD: anybody can write the address that
// brings a tab here, and a tab can be brought here twice. Where the new
// login cannot be signed (the vault's frame in this page keeps no key of the
// account: a browser that keeps frames apart and was started again), ending
// the session first left the person signed out of the app, with their
// passkey as the only way back, for an address they did not write.
//
// THE RULE (`onceMore`). The vault's frame is asked first whether a key of
// the account is kept where the new login would be signed, BEFORE anything
// is ended:
//
// 1. A KEY IS KEPT: as it was. The app's session is ended, the login is made
//    anew, and the visitor goes back to the app: no press, no passkey.
// 2. NO KEY, OR THE VAULT COULD NOT BE ASKED: NOTHING IS ENDED. The try is
//    noted, and the visit goes on by the ordinary road with the session the
//    app has.
// 3. HERE AGAIN AFTER THAT TRY: the page stops and says so (`refusedWords`),
//    with "Try again" and the way to the visitor's accounts. Nothing is
//    ended by the page itself.
//
// THE PERSON'S OWN PRESS of "Try again" on that screen IS their word
// (`noteTryAgain`, `takeTryAgain`): the load that follows it does what the
// page once did by itself. It ends the app's session, makes the login anew,
// and where no key is kept asks for the account's passkey, once. The press
// is noted in the tab for that one load and taken up once; the load is a
// round a person pressed for (`pressedAddress`), never a quiet one.
//
// WHAT IS LEFT: "a key is kept" is not "a new login is in hand". Where a key
// is kept and the login then fails all the same (the account's key was
// replaced on another device, the node does not answer), the session is
// ended and none is made, as before. A login made while the kept one stands
// is host:login's to offer.

/** What the page does with a visitor an app sent straight back, the node honouring this browser's own session. */
export type OnceMore = "anew" | "goes-on" | "stops";

/**
 * `retried`: the page tried once more for this app a moment ago, and the
 * visitor is here again. `keyKept`: whether the vault's frame in this page
 * keeps a key of the account (undefined: it could not be asked).
 */
export const onceMore = (retried: boolean, keyKept: boolean | undefined): OnceMore => (retried ? "stops" : keyKept === true ? "anew" : "goes-on");

/**
 * What the screen says under its title, of the app's `host`. That the
 * passkey is not needed again is said ONLY WHERE A KEY IS KEPT: where none
 * is, "Try again" asks for it, and nothing is said in that sentence's place.
 */
export const refusedWords = (host: string, keyKept: boolean | undefined): string => `${host} did not accept the sign-in and sent you back here.${keyKept === true ? " Your passkey is not needed again." : ""}`;

/** The name a press of "Try again" for `app` is noted under, in the tab's own storage. */
export const tryAgainKey = (app: string): string => `psibase.sign-in.try-again.${app}`;
/** How long a press stands for the load that follows it. */
export const TRY_AGAIN_MS = 10_000;

/** The person pressed "Try again" at `now`: noted for the one load that follows. */
export const noteTryAgain = (storage: Pick<Storage, "setItem">, key: string, now: number): void => storage.setItem(key, String(now));

/**
 * Whether this load follows a press of "Try again" on this page, in this
 * tab, a moment ago. TAKEN UP ONCE: the note is gone whatever it said, so a
 * later load of the same address is an address again, and not a press.
 */
export const takeTryAgain = (storage: Pick<Storage, "getItem" | "removeItem">, key: string, now: number): boolean => {
    const kept = storage.getItem(key);
    storage.removeItem(key);
    if (kept === null || !/^\d+$/.test(kept)) return false;
    const since = now - Number(kept);
    return since >= 0 && since < TRY_AGAIN_MS;
};

/**
 * The address the press goes to: this page's own (`pathname`, `search`), as
 * a round a person pressed for. `asked=1` is what a page's own "Sign in"
 * writes; such a round is never the quiet one, whatever brought the tab here.
 */
export const pressedAddress = (pathname: string, search: string): string => {
    const query = new URLSearchParams(search);
    query.delete("quiet");
    query.set("asked", "1");
    return `${pathname}?${query}`;
};
