// THE ONE DOOR FOR "THE PERSON CHOSE THIS ACCOUNT FOR THIS APP" ON THE SIGN-IN PAGES (gofractally/psibase#3452).
// A choice is said in three places: a log-in the person pressed for, or the first log-in of an account they made in a
// sign-up that the page's own record of it names (main.ts `signIn`), an account made, recovered or brought in on the
// account step (main.ts `pageContext`, its `enterApp`), and a row pressed, "Continue as <name>" (account.ts `enter`).
// Each of them does two things, and does them HERE, so that the three cannot drift apart:
//   1. THE STANDING NOTE THAT THE DOCK WAS LEFT IS DROPPED, by the rule (../host/entered-as.ts `askerEnteredByPerson`),
//      AT ONCE: nothing is awaited before it. The dock's page names the account from the node's word before the frame
//      under it has entered. A tab that left the dock then, or a browser that ended, never reached the frame's own drop
//      (../host/frame.ts `enter`), and the note stood over somebody who had logged in: at the next start the dock
//      showed "Welcome back" with one press, "Sign in as <account>".
//   2. THE VAULT'S OWN PAGE IS TOLD of the choice, so that it does not ask the same question again.
// A telling that fails does not bring the note back: the drop answers the person's doing, not the vault's word.
//
// The two doings and the round's `quiet` are DOORS, so that this is under test without a page. The page's own door,
// wired: ./passkey.ts `personChose`. The telling is not exported from there: no site can tell the vault and pass this by.
import { askerEnteredByPerson } from "../host/entered-as";

export type ChoiceDoors = {
    /** Drops the standing note of the asker named; none named, nothing is done (../left-list.ts `forgetAskerLeft`). */
    drop: (asker: string | undefined) => void;
    /** Tells the vault's own page that `account` is the person's choice for `app`. */
    tell: (app: string, account: string) => Promise<void>;
    /** Whether the round is a quiet one, as the page reads it (./quiet.ts). */
    quiet: () => boolean;
};

/** The door over `doors`. It ends as the telling ends: a telling that rejects is the caller's to hear of. */
export const personChoseBy =
    (doors: ChoiceDoors) =>
    (app: string, account: string): Promise<void> => {
        doors.drop(askerEnteredByPerson(app, account, true, doors.quiet()));
        return doors.tell(app, account);
    };
