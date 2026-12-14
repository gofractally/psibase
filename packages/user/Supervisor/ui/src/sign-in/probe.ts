// The network's front page is public (gofractally/psibase#2329): it is
// served to a visitor without a session of its own. Someone who is signed
// in on this browser but has not been to the front page yet looks the same
// to it as a stranger, and would be shown the landing page. The front page
// frames this page to ask one thing: is this browser signed in?
//
// The answer is a yes or no, never who. It is posted to the front page's
// origin only (`www`, the one app that is entered as whoever is signed in
// without asking; device.ts ENTERED_AS_CURRENT_USER), so no other app can
// learn even that. On a yes the front page sends the browser through the
// sign-in page, which enters it with no prompt.
//
// THE DOCK (`home`, gofractally/psibase#2444, an experiment) is answered
// too, and for the same reason the front page is: it is the network's own
// page, public, and entered as whoever is signed in without asking
// (device.ts ENTERED_AS_CURRENT_USER, which says why that is safe). Why the
// answer goes to named origins only: "this browser is signed in to the
// network" is something an app must not learn of a visitor who has not
// chosen an account for it. That still holds: the answer is posted to ONE
// exact origin at a time, and the browser hands a message to a window only
// if its origin is the one named. Where the browser says which page framed
// this one, only that asker is posted to (./probe-askers.ts).
import { loadGuestSession, rootHost } from "../guest-session";
import { DOCK_APP } from "../host/origin";
import { signedButApart } from "../signed-mark";
import { askersToAnswer } from "./probe-askers";

const FRONT_PAGE = "www"; // live/home-page.ts HOME_PAGE_APP

/** The pages that are answered: the front page and the dock. */
const ASKERS = [FRONT_PAGE, DOCK_APP];

const signedIn = (asker: string): boolean => {
    // Framed here in a browser that keeps this page's storage apart under the
    // front page (Safari, gofractally/psibase#2376), none of what is read
    // below can be seen. The sign-in pages' mark can (signed-mark.ts): it
    // says this browser knows an account. The sign-in page, which the front
    // page then goes through quietly, reads the records themselves and
    // sends a visitor it would have to ask straight back.
    if (signedButApart()) return true;
    if (!loadGuestSession()) return false;
    try {
        const device = JSON.parse(
            window.localStorage.getItem("psibase.accounts.v1") ?? "{}",
        ) as {
            current?: unknown;
            accounts?: { name?: string; held?: boolean }[];
            apps?: Record<string, string>;
        };
        // Someone who logged out of the front page (or the dock) is not brought back in to it.
        if (device.apps?.[asker] === "") return false;
        return (
            typeof device.current === "string" &&
            !!device.accounts?.some((a) => a.name === device.current && a.held !== false)
        );
    } catch {
        return false;
    }
};

const originOf = (asker: string) => `${window.location.protocol}//${asker}.${rootHost()}`;

if (window.parent !== window) {
    // (Only the asker that framed this page, where the browser says which that is: ./probe-askers.ts.)
    for (const asker of askersToAnswer(ASKERS, originOf, window.location.ancestorOrigins as ArrayLike<string> | undefined))
        window.parent.postMessage({ type: "PSIBASE_SIGNED_IN", signedIn: signedIn(asker) }, originOf(asker));
}
