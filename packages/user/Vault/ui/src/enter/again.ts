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
//      account, good for two minutes, gone once taken). AND THE NOTE IS
//      THIS VISIT'S OWN: it holds a mark made with it, which the sign-in
//      page puts in the one address it sends the tab to (`en`) and nowhere
//      else.
//
// Anything else is as it was: the question, or, for a round nobody pressed
// for, nothing at all.
//
// THE NOTE IS ASKED FOR LAST, AND ONLY WHERE IT DECIDES (`givenAgain`). The
// node says that nothing is in transit with a 404, which a browser lists as
// a failed request (transit.ts, "NOTHING IS ASKED FOR WHERE NOTHING CAN
// BE"). So 1 and 2, which this page knows by itself, are worked out first,
// and the address must carry a mark: only then can the note change what the
// page does, and only then is the node asked.
//
// WHICH ROUNDS CARRY A MARK (Supervisor ui sign-in/quiet-entry.ts): the
// round nobody pressed for, into an app the sign-in page's record has
// entered as the account; the DOCK'S OWN round that came with a request of
// the vault's frame, where that record had the dock entered as the account
// (rule 5; gofractally/psibase#3359); and the round, with such a request,
// in which the sign-in page TOOK UP AN ARRIVAL of the account at the app
// (rule 6; gofractally/psibase#3413): the one round a new account is sent
// on from the app it was made for, in a browser that keeps a framed
// page's storage apart, where the grant asked for is the one this vault
// made at the sign-up a moment before (passkey/page.ts). Nothing of the
// rule changes for any of them: 1 and 2 are this page's own and decide,
// and where one of them does not hold the page does as ever (its
// question; in a round nobody pressed for, nothing at all). Any other
// round a person pressed for carries no mark, and makes no such request.
//
// A NOTE THAT IS NOT TAKEN (1 or 2 did not hold in its round, or the tab
// never came) stays with the node until its two minutes are up. It is of no
// use to any other visit: no other address carries its mark, an address is
// all a page of another origin can write, and the next round that leaves a
// note leaves it in this one's place.
//
// WHAT ENDS IT. The app's own "Log out": the sign-in page's record no
// longer has the app entered as the account, and no note is sent (3); a
// note of an arrival at the app that no sign-in page has taken up yet goes
// with the Log out too (Supervisor ui arrived-list.ts `forgetArrival`).
// "Sign out" in the dock, which raises the account's epoch: the kept key
// goes (1), and the record is behind (2); and what is in transit on this
// host goes with it (passkey/ops.ts `pk/forget-account`). A raised epoch,
// and a key that was forgotten, the same way.
import { accountNamePattern, appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { put, take } from "../transit";
import { readChosen, stands } from "./chosen";
import { fromB64Url, toB64Url } from "./transport";

/** What the vault's own page knows BY ITSELF as it decides: nothing of it is asked of the node. */
export interface Asked {
    /** Its own copy of the account's vault and signing key was whole: the passkey was not needed in this visit. */
    withoutPasskey: boolean;
    /** Its record of the app's partition for the account (make-grant.ts), as stored; undefined: none. */
    given: { epoch?: unknown } | undefined;
    /** The account's epoch now (enter/epoch.ts `epochs`); undefined: it has none here, or it cannot be read. */
    epoch: number | undefined;
    /** The mark of the sign-in page's note, as this visit's address carries it (`en`, read with `markOf`); undefined: it carries none. */
    mark: string | undefined;
}

/** A mark: 16 bytes of the browser's own making, as text. */
const MARK = /^[A-Za-z0-9_-]{22}$/;

/** `text`, if it is a note's mark; else nothing. */
export const markOf = (text: unknown): string | undefined => (typeof text === "string" && MARK.test(text) ? text : undefined);

/**
 * Whether the sign-in page's note can change what the page does: everything
 * the page knows by itself says "the grant that was given before" (the
 * record's epoch is the standing one itself, a number: one that says none,
 * or anything else, is not it), and this visit's address carries a mark.
 */
export const noteDecides = (it: Asked): it is Asked & { mark: string } =>
    it.withoutPasskey && it.given !== undefined && it.epoch !== undefined && it.given.epoch === it.epoch && markOf(it.mark) !== undefined;

/**
 * Whether the grant is the one that was given before, to be given again
 * with no question. The note is taken LAST, and only where it decides: the
 * node is asked nothing anywhere else. `entered`: how the note is taken
 * (`takeEntered`).
 */
export const givenAgain = async (it: Asked, app: string, account: string, entered: typeof takeEntered = takeEntered): Promise<boolean> =>
    noteDecides(it) && (await entered(app, account, it.mark));

/**
 * For the vault's frame in the sign-in page (passkey/ops.ts `pk/entered`):
 * that page's own record has `app` entered as `account`, and it goes on by
 * itself. Not a press: the note of a press is `noteChosen`. Answers the
 * note's mark, for the one address the tab is sent to.
 */
export const noteEntered = async (app: string, account: string): Promise<string> => {
    if (!appNamePattern.test(app) || !accountNamePattern.test(account)) throw new Error("not an app and an account");
    const mark = toB64Url(crypto.getRandomValues(new Uint8Array(16)));
    await put("entered", toB64Url(new TextEncoder().encode(JSON.stringify({ v: 1, app, account, at: Date.now(), mark }))));
    return mark;
};

/** The mark a note holds; nothing if it holds none, or is no note. */
const markIn = (value: string | undefined): string | undefined => {
    if (!value) return undefined;
    try {
        return markOf((JSON.parse(new TextDecoder().decode(fromB64Url(value))) as { mark?: unknown }).mark);
    } catch {
        return undefined;
    }
};

/**
 * Takes the note (it is gone from then on, whatever it said) and says
 * whether the sign-in page said just now, FOR THE VISIT THAT CARRIES `mark`,
 * that it has `app` entered as `account`. Absent, another app, another
 * account, another visit's, taken before, or too old: no. Without a mark
 * nothing is asked, and nothing is taken.
 */
export const takeEntered = async (app: string, account: string, mark: string): Promise<boolean> => {
    if (markOf(mark) === undefined) return false;
    const value = await take("entered");
    return stands(readChosen(value), app, account) && markIn(value) === mark;
};
