// IS THIS BROWSER SIGNED IN? A page the node serves to somebody it names no account for cannot tell a stranger from
// someone who is signed in on this browser and has not been to that page yet. Such a page frames this one, unseen, to
// ask that one thing (common-lib account.ts `askSignedIn`).
//
// The answer is a yes or no, never who. It is posted to the askers' origins only (./probe-askers.ts `ASKERS`), so no
// other app can learn even that. On a yes the asker sends the browser through the sign-in page, which enters it with
// no prompt.
//
// THE ONE ASKER IS THE DOCK (`home`, gofractally/psibase#2444): the network's own page, public, and entered as
// whoever is signed in without asking (device.ts ENTERED_AS_CURRENT_USER, which says why that is safe). Why the
// answer goes to named origins only: "this browser is signed in to the network" is something an app must not learn
// of a visitor who has not chosen an account for it. The answer is posted to ONE exact origin at a time, and the
// browser hands a message to a window only if its origin is the one named. Where the browser says which page framed
// this one, only that asker is posted to (./probe-askers.ts).
//
// THE FRONT PAGE (`www`) was the first asker and is none since gofractally/psibase#3405: today's front page is one
// static page, which frames nothing (./probe-askers.ts `ASKERS` says the rest).
import { loadGuestSession, rootHost } from "../guest-session";
import { askerLeft } from "../left-list";
import { signedButApart } from "../signed-mark";
import { answerFor } from "./probe-answer";
import { ASKERS, askersToAnswer } from "./probe-askers";

/** What this page sees from where it is framed; the answer is ./probe-answer.ts's. */
const signedIn = (asker: string): boolean => {
    let record: string | null = null;
    try {
        record = window.localStorage.getItem("psibase.accounts.v1");
    } catch {
        // No storage here: nothing is kept.
    }
    // (`left`: the note of this host that the asker was left, which stands where the record above is gone with its storage.)
    return answerFor(asker, { apart: signedButApart(), guest: !!loadGuestSession(), record, left: askerLeft(asker) });
};

const originOf = (asker: string) => `${window.location.protocol}//${asker}.${rootHost()}`;

if (window.parent !== window) {
    // (Only the asker that framed this page, where the browser says which that is: ./probe-askers.ts.)
    for (const asker of askersToAnswer(ASKERS, originOf, window.location.ancestorOrigins as ArrayLike<string> | undefined))
        window.parent.postMessage({ type: "PSIBASE_SIGNED_IN", signedIn: signedIn(asker) }, originOf(asker));
}
