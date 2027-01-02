// AN ENROLLMENT'S ROUND ON THE SIGN-IN PAGE. (../enroll-note.ts says what an enrollment is, and what crosses between
// this page and this origin's frame under the dock's page.)
//
// The dock sends the tab here with an address that names the round: `enroll=<word>&account=<name>`, the dock as the
// app, and the path of the dock to go back to. ALL THAT THE PAGE DOES FOR SUCH AN ADDRESS IS HERE, and it ends by
// sending the tab back to the dock, whatever became of the round: nothing of this page is shown for it.
//
//   THE TAB ARRIVES   the note the frame left is taken, once. WHERE THERE IS NO NOTE THAT IS THIS ROUND'S (its word,
//                     its name, its path, and the address names the dock), NOTHING IS MADE AND NOTHING IS KEPT: an
//                     address names a round and makes nothing by itself, whoever wrote it. (So too in a browser that
//                     keeps a framed origin's localStorage apart from its pages: the note the frame left is not in
//                     this page's storage.) Where there is one, AN OUTCOME KEPT FOR THE NAME THAT SAYS A VAULT WAS
//                     MADE IS ENDED FIRST (an earlier round's, of this tab or another: the vault's page, where it
//                     goes on to the making, makes the name's unfinished vault anew, and the keys such an outcome
//                     names are then the vault's no longer), and the visitor goes on to the vault's page, which
//                     makes a passkey and a vault for the new name. An outcome that says NO vault was made is not
//                     ended there: its round is still to be told why.
//   THE TAB IS BACK   from the vault's page, with what this tab asked for there: the outcome is kept for the frame.
//                     WHERE A VAULT WAS MADE, the new passkey's guest session is made and kept first, as a sign-up
//                     makes one: the frame reads the new account's record as that guest. THE NEW ACCOUNT'S TWO
//                     PUBLIC KEYS ARE KEPT WITH THE OUTCOME, as the vault's frame in this page described them with
//                     what the passkey unlocked (`pairOf`): the frame under the dock has them from there, and asks
//                     no vault for them. What the passkey unlocked is then left with the vault (`outcomeOf`); at
//                     every other end the vault is told to forget it. A session that could not be made, or a pair
//                     that is not this round's, is an outcome that says no vault was made: the passkey and the vault
//                     the vault's page made are left in this browser then, and a later round for the name starts
//                     that vault again.
//
// THE APP THE ROUND WAS BEGUN FOR goes from the note this page took to the outcome it keeps for a vault that was made.
// Across the visit to the vault's page it is in this tab's own record of the visit (passkey.ts `Resume`), and it is
// never read from an address: the address's app is the dock. A record of the visit that names no app is of no round
// that made a vault: the outcome says that none was made.
//
// NO DATABASE OF THIS ORIGIN TAKES PART: the note, the outcome and the two keys are all in localStorage, so a round
// goes on alike where a browser shares a framed origin's databases with its pages and where it keeps them apart
// (../enroll-note.ts says the three ways).
import { isAccountName } from "../../../../../shared-ui/lib/account-form.ts";
import { type EnrollCause, type EnrollNote, type EnrollOutcome, isWord, keyOf } from "../enroll-note";
import { DOCK_APP } from "../host/origin";

import { Cancelled, type Returned, type Unlocked, Unsupported } from "./passkey";

/** The round an address names. */
export interface EnrollNamed {
    word: string;
    name: string;
}

/** The round the page's address names, where it names one whole: a word and a name, each what it is to be. */
export const enrollNamed = (query: URLSearchParams): EnrollNamed | undefined => {
    const word = query.get("enroll");
    const name = query.get("account");
    return isWord(word) && name !== null && isAccountName(name) ? { word, name } : undefined;
};

/** What the page does the round with. */
export interface RoundHands {
    /** The app and the path the page read from its address (destination.ts). */
    going: { app: string; path: string };
    /** The note, taken (../enroll-note.ts `takeNote`). */
    note: () => EnrollNote | undefined;
    /** Ends an outcome kept for `name` that says a vault was made (../enroll-note.ts `endOutcomeFor`). */
    end: (name: string) => void;
    /**
     * Sends the visitor to the vault's page to have a passkey and a vault made for the new name: the page is left, and
     * this does not return. It rejects where the visitor was not sent. `app`: the app the note named, which the tab's
     * own record of the visit carries to the way back.
     */
    make: (round: EnrollNamed & { app: string }) => Promise<never>;
    /** The guest session of what the new passkey unlocked, made with the node and kept. */
    session: (unlocked: Unlocked) => Promise<void>;
    /** Keeps the outcome (../enroll-note.ts `keepOutcome`): a vault that was made with the round's app and its two keys as text. */
    keep: (outcome: EnrollOutcome<string>) => void;
    /** Sends the tab back to the app the address names, at its path. */
    home: () => Promise<void> | void;
}

/**
 * WHY THE VAULT'S PAGE MADE NO VAULT, from what the tab came back with: a device whose passkey cannot give the
 * secret; else the page's own word, where it is one of the three it says of a new name; else that it was not made
 * (the person gave it up, the network cannot make accounts or did not answer, the making failed).
 */
const causeOf = (back: Returned): EnrollCause => {
    if (back.error instanceof Unsupported) return "no-secret";
    if (back.error instanceof Cancelled) return "not-made";
    return back.cause === "taken" || back.cause === "held" || back.cause === "not-read" ? back.cause : "not-made";
};

/** The text of one key as the vault's frame said it, where it is the first of its kind (sequence 0) and a whole key (../enroll-note.ts `keyOf`). Nothing for any other, and where none is said. */
const firstKey = (said: { key?: unknown; seq?: unknown } | undefined): string | undefined => {
    const key = said?.key;
    return said?.seq === "0" && typeof key === "string" && keyOf(key) ? key : undefined;
};

/**
 * THE NEW ACCOUNT'S TWO PUBLIC KEYS, from what the vault's frame said of what the passkey unlocked (passkey.ts
 * `Unlocked.made`: the account the passkey was just made for, and that account's two keys as text). THE PAIR IS TAKEN
 * ONLY WHERE THAT ACCOUNT IS THE ROUND'S NAME AND BOTH KEYS ARE THE FIRST OF THEIR KIND, which is what a new account
 * is made with, and only where each is a whole key (`firstKey`). The text is handed on as it came. Nothing for
 * anything else: no `made`, another account's, a later key, a key that is missing or not whole. (What the vault's
 * frame said is read as it lies: nothing here leans on its shape.)
 */
const pairOf = (unlocked: Unlocked, name: string): { owner: string; active: string } | undefined => {
    const made = unlocked.made;
    if (made?.account !== name) return undefined;
    const [owner, active] = [firstKey(made.owner), firstKey(made.active)];
    return owner !== undefined && active !== undefined ? { owner, active } : undefined;
};

/**
 * What became of the round `named`, from what the tab came back with. `app`: the app the round was begun for, as this
 * tab's own record of the visit carries it (what the note named), read as it lies there. A VAULT IS SAID TO BE MADE
 * ONLY WITH ONE: the record of a visit that names no app is of no round that can be said to have made a vault.
 */
const outcomeOf = async (
    back: Returned,
    named: EnrollNamed,
    app: unknown,
    hands: RoundHands,
): Promise<{ is: "made"; app: string; owner: string; active: string } | { is: "cancelled"; cause: EnrollCause }> => {
    if (!back.unlocked) return { is: "cancelled", cause: causeOf(back) };
    try {
        await hands.session(back.unlocked);
        const pair = pairOf(back.unlocked, named.name);
        if (!pair || typeof app !== "string") return { is: "cancelled", cause: "not-made" };
        // WHERE A VAULT WAS MADE, WHAT THE PASSKEY UNLOCKED IS LEFT WITH THE VAULT, under its handle: it stays there
        // for the vault's own time (ten minutes at most) and goes at any sign-out. The new account's first
        // transaction is what it is left for. (`kept`: the `wipe` below then releases nothing. passkey.ts
        // `Unlocked`.)
        back.unlocked.kept = true;
        return { is: "made", app, ...pair };
    } catch {
        return { is: "cancelled", cause: "not-made" };
    } finally {
        // (A session that could not be made, no pair that is this round's, or no app in the tab's record: the
        // outcome says no vault was made, and the vault is told to forget what the passkey unlocked.)
        back.unlocked.wipe();
    }
};

/**
 * THE ROUND'S STEP ON THIS PAGE, for an address with `enroll`. `named`: the round the address names, nothing where it
 * names none whole. `back`: what the tab came back from the vault's page with, where it is back with what it asked
 * for there.
 */
export const enrollStep = async (named: EnrollNamed | undefined, back: Returned | undefined, hands: RoundHands): Promise<void> => {
    // (A round is the dock's: an address that names another app names no round.)
    const round = hands.going.app === DOCK_APP ? named : undefined;
    if (back) {
        // BACK FROM THE VAULT'S PAGE. Only what this tab asked for there FOR THIS ROUND is an outcome of it; what it
        // asked for as anything else is given up. (The round's app is the one this tab's record of the visit
        // carries. Nothing is compared with it: the note is gone, and the address names the dock.)
        if (round && back.resume.kind === "enroll" && back.resume.word === round.word && back.resume.name === round.name)
            hands.keep({ ...round, ...(await outcomeOf(back, round, back.resume.app, hands)) });
        else back.unlocked?.wipe();
    } else if (round) {
        const note = hands.note();
        if (note && note.word === round.word && note.name === round.name && note.path === hands.going.path) {
            // A NEW ROUND FOR THIS NAME GOES ON FROM HERE: an outcome kept for the name that says a vault was made
            // is an earlier round's, and it ends BEFORE the visitor is sent on. (One that says none was made names
            // no key and stays, for its round to be told why.) Only here: with no note that is this round's, or at
            // an address that names another app, nothing is ended (an address alone ends nothing), and nothing is
            // on the way back.
            hands.end(round.name);
            try {
                await hands.make({ ...round, app: note.app });
            } catch {
                // The visitor was not sent to the vault's page: nothing was made.
                hands.keep({ ...round, is: "cancelled", cause: "not-made" });
            }
        }
    }
    await hands.home();
};
