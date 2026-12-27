// THE DOCK (`home`, gofractally/psibase#2444, an experiment) is public: it is
// served to a visitor without a session of its own. Someone who is signed in
// on this browser but has not been to the dock yet looks the same to it as a
// stranger. The dock frames this page to ask one thing: is this browser
// signed in?
//
// The answer is a yes or no, never who. It is posted to the dock's origin
// only: the dock is the network's own page, entered as whoever is signed in
// without asking (device.ts ENTERED_AS_CURRENT_USER, which says why that is
// safe). On a yes the dock sends the browser through the sign-in page, which
// enters it with no prompt.
//
// Why the answer goes to a named origin only: "this browser is signed in to
// the network" is something an app must not learn of a visitor who has not
// chosen an account for it. No page is answered by any other name. The
// answer is posted to ONE exact origin, and the browser hands a message to a
// window only if its origin is the one named. Where the browser says which
// page framed this one, the answer is posted only if that page is the asker
// (./probe-askers.ts).
import { loadGuestSession, rootHost } from "../guest-session";
import { DOCK_APP } from "../host/origin";
import { signedButApart } from "../signed-mark";
import { answerFor } from "./probe-answer";
import { askersToAnswer } from "./probe-askers";

/** The pages that are answered: the dock, and no other. */
const ASKERS = [DOCK_APP];

/** What this page sees from where it is framed; the answer is ./probe-answer.ts's. */
const signedIn = (asker: string): boolean => {
    let record: string | null = null;
    try {
        record = window.localStorage.getItem("psibase.accounts.v1");
    } catch {
        // No storage here: nothing is kept.
    }
    return answerFor(asker, { apart: signedButApart(), guest: !!loadGuestSession(), record });
};

const originOf = (asker: string) => `${window.location.protocol}//${asker}.${rootHost()}`;

if (window.parent !== window) {
    // (Only the asker that framed this page, where the browser says which that is: ./probe-askers.ts.)
    for (const asker of askersToAnswer(ASKERS, originOf, window.location.ancestorOrigins as ArrayLike<string> | undefined))
        window.parent.postMessage({ type: "PSIBASE_SIGNED_IN", signedIn: signedIn(asker) }, originOf(asker));
}
