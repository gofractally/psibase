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
//                     keeps a framed origin's storage apart from its pages: the note the frame left is not in this
//                     page's storage.) Where there is one, THE ROUND'S WORD IS LOOKED FOR IN THIS PAGE'S DATABASE,
//                     where the frame left it too. Found: the visitor goes on to the vault's page, which makes a
//                     passkey and a vault for the new name. NOT FOUND: the round ends here, before anything is sent
//                     to the vault's page, and that is kept as its outcome (`enrollStep` says why).
//   THE TAB IS BACK   from the vault's page, with what this tab asked for there: the outcome is kept for the frame.
//                     WHERE A VAULT WAS MADE, the new passkey's guest session is made and kept first, as a sign-up
//                     makes one: the frame reads the new account's record as that guest. What the passkey unlocked
//                     is then left with the vault (`outcomeOf`); at every other end the vault is told to forget it.
//                     A session that could not be made is an outcome that says no vault was made: the passkey and
//                     the vault the vault's page made are left in this browser then, and a later round for the name
//                     starts that vault again.
import { isAccountName } from "../../../../../shared-ui/lib/account-form.ts";
import { type EnrollCause, type EnrollNote, type EnrollOutcome, isWord } from "../enroll-note";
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
    /** Whether the round's word lies in this page's database, taken out with the look (../enroll-note.ts `takeWord`). It never rejects: a database that cannot be read says no. */
    found: (word: string) => Promise<boolean>;
    /** Sends the visitor to the vault's page to have a passkey and a vault made for the new name: the page is left, and this does not return. It rejects where the visitor was not sent. */
    make: (named: EnrollNamed) => Promise<never>;
    /** The guest session of what the new passkey unlocked, made with the node and kept. */
    session: (unlocked: Unlocked) => Promise<void>;
    /** Keeps the outcome (../enroll-note.ts `keepOutcome`). */
    keep: (outcome: EnrollOutcome) => void;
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

/** What became of the round, from what the tab came back with. */
const outcomeOf = async (back: Returned, hands: RoundHands): Promise<{ is: "made" } | { is: "cancelled"; cause: EnrollCause }> => {
    if (!back.unlocked) return { is: "cancelled", cause: causeOf(back) };
    try {
        await hands.session(back.unlocked);
        // WHERE A VAULT WAS MADE, WHAT THE PASSKEY UNLOCKED IS LEFT WITH THE VAULT, under its handle: it stays there
        // for the vault's own time (ten minutes at most) and goes at any sign-out. The new account's first
        // transaction is what it is left for. (`kept`: the `wipe` below then releases nothing. passkey.ts
        // `Unlocked`.)
        back.unlocked.kept = true;
        return { is: "made" };
    } catch {
        return { is: "cancelled", cause: "not-made" };
    } finally {
        // (A session that could not be made: the outcome says no vault was made, and the vault is told to forget what the passkey unlocked.)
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
        // asked for as anything else is given up.
        if (round && back.resume.kind === "enroll" && back.resume.word === round.word && back.resume.name === round.name) hands.keep({ ...round, ...(await outcomeOf(back, hands)) });
        else back.unlocked?.wipe();
    } else if (round) {
        const note = hands.note();
        if (note && note.word === round.word && note.name === round.name && note.path === hands.going.path) {
            // THE NOTE WAS TAKEN, SO THIS PAGE'S localStorage IS THE FRAME'S. ITS DATABASES MAY STILL NOT BE: a browser
            // may share a framed origin's localStorage with that origin's pages and keep its databases apart
            // (../signed-mark.ts `asksVault` says what that state is). The frame left the round's word in its
            // database too, so a page that does not find the word has other databases than the frame, and THE ROUND
            // ENDS HERE, BEFORE ANYTHING IS SENT TO THE VAULT'S PAGE: no passkey is asked for and no vault is made.
            // The outcome says so, and crosses: it is kept in localStorage.
            //
            // THIS LEANS ON ONE THING: that a browser which keeps THIS origin's databases apart from its pages keeps
            // the VAULT origin's apart in the same way. It is the vault's databases that decide whether a round can
            // end well (the keys of the vault its page makes reach the frame only through the vault's frame, out of
            // the vault's database: Vault ui keystore.ts `ks/made-keys`), and this page can look only into its own
            // origin's. Where the two differ, a round that could have gone on ends here, or a vault is made whose
            // keys the frame cannot be given (../host/enroll.ts `noKeysCame`).
            if (!(await hands.found(round.word))) {
                hands.keep({ ...round, is: "cancelled", cause: "kept-apart" });
            } else {
                try {
                    await hands.make(round);
                } catch {
                    // The visitor was not sent to the vault's page: nothing was made.
                    hands.keep({ ...round, is: "cancelled", cause: "not-made" });
                }
            }
        }
    }
    await hands.home();
};
