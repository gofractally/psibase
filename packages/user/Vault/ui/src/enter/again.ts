// THE SAME GRANT, GIVEN AGAIN WITH NO QUESTION (gofractally/psibase#3208).
//
// A browser that keeps a framed page's storage apart drops, when it ends,
// what the frames under a page had stored (Safari): the keys the vault's
// frame under an app's pages was given. The vault's own page still has the
// account's vault, its unlock and its signing key, and its own record that
// this app was given this account. Handing that app's pages the same grant
// once more gives nothing new to nobody new: it is what the frame would
// still hold in a browser that keeps a frame's storage. So the vault's own
// page (enter/page.ts) gives it again without its question, and without the
// passkey, where ALL of this holds, and only there:
//
//   1. ITS OWN COPY NEEDED NO PASSKEY in this visit: the account's vault,
//      its kept unlock and a kept signing key are in this page's storage,
//      and the account's epoch still stands (page.ts `ownCopy`, by the rule
//      every page of the vault applies as it starts).
//   2. ITS RECORD OF THE GRANT says this app was given this account AT THE
//      EPOCH THAT STILL STANDS: enter/make-grant.ts writes the epoch beside
//      the partition's secret once a grant is made. A record without one
//      (it was written before this) is "not given".
//   3. THE SIGN-IN PAGE SAID SO FOR THIS VISIT: that ITS OWN record has the
//      app entered as the account (`noteEntered`, carried as the note of a
//      press is, enter/chosen.ts: through the node, for this app and this
//      account, good for two minutes, gone once taken).
//
// Anything else is as it was: the question, or, for a round nobody pressed
// for, nothing at all.
//
// WHAT ENDS IT. The app's own "Log out": the sign-in page's record no
// longer has the app entered as the account, and no note is sent (3).
// "Sign out" in the dock, which raises the account's epoch: the kept key
// goes (1), and the record is behind (2). A raised epoch, and a key that
// was forgotten, the same way.
import { accountNamePattern, appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { put, take } from "../transit";
import { readChosen, stands } from "./chosen";
import { toB64Url } from "./transport";

/** What the vault's own page knows as it decides. */
export interface Asked {
    /** Its own copy of the account's vault and signing key was whole: the passkey was not needed in this visit. */
    withoutPasskey: boolean;
    /** Its record of the app's partition for the account (make-grant.ts), as stored; undefined: none. */
    given: { epoch?: unknown } | undefined;
    /** The account's epoch now (enter/epoch.ts `epochs`); undefined: it has none here, or it cannot be read. */
    epoch: number | undefined;
    /** The sign-in page's note for this app and this account was there, and is taken. */
    entered: boolean;
}

/**
 * Whether the grant is the one that was given before, to be given again
 * with no question. (The record's epoch is the standing one itself, a
 * number: one that says none, or anything else, is not it.)
 */
export const givenAgain = (it: Asked): boolean => it.withoutPasskey && it.entered && it.given !== undefined && it.epoch !== undefined && it.given.epoch === it.epoch;

/**
 * For the vault's frame in the sign-in page (passkey/ops.ts `pk/entered`):
 * that page's own record has `app` entered as `account`, and it goes on by
 * itself. Not a press: the note of a press is `noteChosen`.
 */
export const noteEntered = async (app: string, account: string): Promise<void> => {
    if (!appNamePattern.test(app) || !accountNamePattern.test(account)) throw new Error("not an app and an account");
    await put("entered", toB64Url(new TextEncoder().encode(JSON.stringify({ v: 1, app, account, at: Date.now() }))));
};

/**
 * Takes the note (it is gone from then on, whatever it said) and says
 * whether the sign-in page said just now that it has `app` entered as
 * `account`. Absent, another app, another account, taken before, or too
 * old: no.
 */
export const takeEntered = async (app: string, account: string): Promise<boolean> => stands(readChosen(await take("entered")), app, account);
