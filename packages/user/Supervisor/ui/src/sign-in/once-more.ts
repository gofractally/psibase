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
// A KEPT KEY THAT WAS REPLACED IS NOT "A KEY IS KEPT" (gofractally/psibase#3369).
// The vault's frame says only THAT it keeps a key of the account, never
// which. Where the account's keys were replaced since (on another device, or
// here in another browser) the kept key signs nothing the node takes: rule 1
// ended the app's session for a login that had to fail, and the screen of
// rule 3 said "Your passkey is not needed again." where the passkey is
// exactly what is needed. So the page asks what it asks everywhere else
// (device.ts `keysReplaced`, the accounts' own check): are the two numbers
// this browser's record has the key made with still the two the account's
// key record names now? Where they are not (`sentBack`: "replaced"):
//
// 0. THE KEY WAS REPLACED: the page shows the screen its accounts show for
//    that state, whatever the two windows say: the first screen, the
//    account's name filled in, saying that its keys were replaced, with its
//    passkey as the way. Nothing is ended and nothing is asked for by the
//    page itself. The same on the load after "Try again". The log-in on that
//    screen is the person's word: once the passkey has opened the account,
//    the login the app refused is given up, and the app is entered with one
//    made now.
//
// And for rules 1 to 3 such a key counts as NO key (`keyKeptNow`).
//
// THE SCREENS NAME WHAT THE ACCOUNT SIGNS IN WITH HERE (`refusedWords`,
// `replacedWords`; gofractally/psibase#3310). An account that was opened on
// this browser with its SECRET KEY typed in a passkey's place (../opened-by.ts)
// signs in here with that key, and these pages never ask it for a passkey.
// Its keys are made of the key and the two numbers as a passkey's are, so
// rule 0 holds for it as for any other; its screen says "secret key" where a
// passkey's account reads "passkey", and so does the screen of rule 3. A
// passkey's sentences are word for word what they were.
// AND AN ACCOUNT WHOSE KEY WAS BROUGHT IN FROM A KEY FILE (device.ts
// `wayBackHere`; gofractally/psibase#3409) has no passkey here: both screens
// say "key file" of it.
//
// WHERE THE PAGE CANNOT SAY (the key record could not be read, there is
// none, this browser's record does not have the account, or the key it
// keeps for the account was brought in and not made from the two numbers:
// device.ts `numbersSpeakFor`): as before, by the vault's answer alone.
//
// WHAT IS LEFT:
// - An account that signs in here with a key that was BROUGHT IN (pasted
//   from a key file): this browser's numbers say nothing of that key, so the
//   page does not say "replaced" of it. Where its SIGNING key was replaced
//   all the same, rules 1 and 3 are as before: the app's session is ended
//   for a login that fails, and the screen of rule 3 says the key file is not
//   needed. The vault's frame answering for the key the record names now
//   would end that too.
// - This browser's numbers speak for the last key THIS PAGE had the vault
//   take. One road puts a key in the vault's frame without this page: the
//   key carried from the vault's own page, in a browser that keeps the frame
//   apart. A frame that lost a newer key and was handed that older one keeps
//   a replaced key under numbers that say "present": rules 1 and 3 as
//   before, in that corner. The vault's frame answering for the key the
//   record names now would end it, here and for the accounts.
// - "A key is kept" is not "a new login is in hand". Where the present key
//   is kept and the login fails all the same (the node does not answer), the
//   session is ended and none is made, as before. A login made while the
//   kept one stands is host:login's to offer.
import type { WayBack } from "../opened-by";

/** What the page does with a visitor an app sent straight back, the node honouring this browser's own session. */
export type OnceMore = "anew" | "goes-on" | "stops";

/**
 * `retried`: the page tried once more for this app a moment ago, and the
 * visitor is here again. `keyKept`: whether a key of the account is kept
 * where the new login would be signed, as `keyKeptNow` has it (undefined:
 * the vault's frame could not be asked).
 */
export const onceMore = (retried: boolean, keyKept: boolean | undefined): OnceMore => (retried ? "stops" : keyKept === true ? "anew" : "goes-on");

/**
 * What the screen says under its title, of the app's `host`. That the
 * passkey is not needed again is said ONLY WHERE A KEY IS KEPT (`keyKeptNow`):
 * where none is, "Try again" asks for it, and nothing is said in that
 * sentence's place. `by`: how the account signs in on this browser
 * (../opened-by.ts). Of an account that signs in here with its secret key
 * the sentence says the key, and nothing of a passkey. And of an account
 * whose key was brought in from a key file (`key-file`: device.ts
 * `wayBackHere`; gofractally/psibase#3409) it says the key file: that
 * account has no passkey here.
 */
export const refusedWords = (host: string, keyKept: boolean | undefined, by: WayBack): string =>
    `${host} did not accept the sign-in and sent you back here.${keyKept === true ? ` Your ${by === "key-file" ? "key file" : by === "key" ? "secret key" : "passkey"} is not needed again.` : ""}`;

/**
 * RULE 0'S SCREEN, IN WORDS: the first screen's line for `account`, whose
 * keys were replaced while this browser has the old ones. It names the way
 * back in, which is what the log-in under it asks for (`by`: how the account
 * signs in on this browser): its secret key for an account that signs in
 * here with that, its passkey for every other.
 * AND ITS KEY FILE for an account whose key was brought in from one
 * (`key-file`: device.ts `wayBackHere`; gofractally/psibase#3409): the
 * log-in under the sentence opens the form for a key file (main.ts
 * `toKeyFile`), and no passkey is asked for such an account.
 */
export const replacedWords = (account: string, by: WayBack): string =>
    `The keys of ${account} were replaced on another device, so this browser can no longer sign as ${account}. Log in with ${account}'s ${by === "key-file" ? "key file" : by === "key" ? "secret key" : "passkey"} to use it here again.`;

/**
 * "A KEY IS KEPT", for `onceMore` and `refusedWords`: the vault's frame in
 * this page says it keeps a key of the account (`vault`; undefined: it could
 * not be asked), AND that key is not one the account no longer has
 * (`replaced`: device.ts `keptKeyReplaced`). A kept key that was replaced
 * counts as no key: nothing is ended for it, and the passkey is never said
 * not to be needed.
 */
export const keyKeptNow = (vault: boolean | undefined, replaced: boolean): boolean | undefined => (replaced ? false : vault);

/** `onceMore`'s three, and the screen of a kept key that was replaced. */
export type SentBack = OnceMore | "replaced";

/**
 * WHAT THE PAGE DOES WITH A VISITOR AN APP SENT STRAIGHT BACK. A kept key
 * that was replaced comes first, whatever the windows say (`retried` or
 * not): "replaced", the screen that says so. Otherwise `onceMore`, by what
 * is kept.
 */
export const sentBack = (retried: boolean, vault: boolean | undefined, replaced: boolean): SentBack => (replaced ? "replaced" : onceMore(retried, keyKeptNow(vault, replaced)));

/**
 * WHETHER A LOG-IN AS `name` IS THE ONE PRESSED ON THE SCREEN THAT SAYS THE
 * ACCOUNT'S KEYS WERE REPLACED (rule 0): the one after which the app's kept
 * login is given up. `shown`: the account that screen stands for IN THIS
 * DOCUMENT (nothing: it is not shown). `back`: the log-in is carried on
 * after the visit to the vault's own page, and this is what the tab kept of
 * it for that way and back (passkey.ts `Resume`).
 *
 * In the document the press was made in: the screen's own account, no
 * other. After the way to the vault's page and back: THE WORD THE TAB KEPT
 * (`renewed`, exactly `true`) AND NOTHING ELSE. The document is a new one
 * and shows no such screen, and an address cannot say it.
 */
export const renewedLogIn = (name: string, shown: string | undefined, back?: { kind: string; renewed?: unknown }): boolean => (back ? back.renewed === true : shown === name);

/**
 * WHETHER A LOG-IN IS ONE A PERSON PRESSED FOR ON THIS PAGE: the only log-in
 * after which the vault's own page is told that the account is their choice
 * for the app, and so asks nothing (main.ts `signIn`; passkey.ts
 * `personChose`, the page's one door for a choice, which also drops the
 * standing note that the dock was left where the choice is for the dock:
 * gofractally/psibase#3452). A log-in the page asks for BY ITSELF (a key
 * round the dock or an app sent the tab on, an arrival nobody pressed for)
 * is nobody's choice: nothing is told, nothing is dropped, and the vault's
 * own page asks what it asks.
 *
 * `pressed`: said by the press itself, in the document it was made in
 * ("Log in" with the name typed, "Other options", a row's "Log in as", the
 * press on the screen that says this device has no key; and an arrival this
 * page sent itself to after a row's press, by its own note: switch-sent.ts).
 * `back`: the log-in is carried on after the visit to the vault's own page,
 * and this is what the tab kept of it for that way and back (passkey.ts
 * `Resume`): THE WORD THE TAB KEPT (`pressed`, exactly `true`) AND NOTHING
 * ELSE. The document is a new one in which nobody pressed, and an address
 * cannot say it.
 */
export const pressedLogIn = (pressed: boolean, back?: { kind: string; pressed?: unknown }): boolean => (back ? back.pressed === true : pressed);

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
