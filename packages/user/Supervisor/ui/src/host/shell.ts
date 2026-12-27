// THE ONE PAGE THAT NAMES THE APP A CHANNEL IS THE VIEW OF: THE DOCK
// (`home.<network>`, packages/user/Home; gofractally/psibase#2444).
//
// THE RULE IT IS AN ALLOWANCE TO: "a page reaches its own app's client
// plugin and no other; the app is read from the ORIGIN of the window that
// posted, never from a message" (frame.ts), and "a transaction for a page
// of app p is signed unasked only if every action's service is p"
// (consent.ts, OWN). WHY THE RULE EXISTS: an app's page is the app
// author's code. The origin is the only thing about a page the browser
// vouches for, so it is the only thing that says whose code is asking.
// A page that could NAME the app it speaks for could ask any app's plugin
// for the user's data and have any app's actions signed without a
// question.
//
// WHY THE DOCK IS ADMITTED: its page is not an app author's code. It is the
// network's own client, at an account no app can take. It holds ONE frame
// of this host for every app it shows, and carries each app's page's
// requests on a channel it opens as that app's view: it names the app, by
// the window it made for the app's own origin (Home ui/src/carry.ts).
//
// WHAT THE ALLOWANCE IS, and all of it:
//   - `viewOf`: a channel opened by the dock's page with `view: <app>` is
//     that app's view. From ANY OTHER ORIGIN a request that names a view
//     is refused whole (`undefined`): it is not served as the origin's own
//     app either, so that a page that tries is seen to fail.
//   - the code that asks is THE APP'S OWN PAGE in a frame, so what the
//     app's own page may have signed, its page in the dock may: its own
//     actions, a transaction several apps' plugins built (JOINED), a
//     standing permission, evidence (consent.ts, "THE DOCK"). That holds
//     for an account-control service's own page too: the dock is
//     implicitly trusted by this host, a router that testifies who sent
//     what, so the page it names sends its own actions as from its own
//     address. (A page of `key-roots` is refused in the dock too:
//     consent.ts.)
//   - the session is the dock's own: who `home` is entered as is the ONE
//     account for every app there, and every "entered as" the check asks
//     is asked of it;
//   - a request made on a dock's channel is one for which ANOTHER app's
//     view can be shown: the dock puts that app's approval page on top
//     and nobody navigates (host.ts `dock-present`).
// The dock carries only `open`, `call`, `close`, `network-name` and its
// own `undecided`; it is admitted here by name.
//
// NO OTHER NAME HAS STANDING HERE, AND NO CHANNEL IS MARKED A TERMINAL'S.
// A mark that is not the dock's is REFUSED where it is met (frame.ts
// `open`, remote.ts `attach`, consent.ts), and so is the word `terminal`
// from a page or a frame (frame.ts `open`, remote.ts `attach`): not passed
// over, so that a page that still says them is given nothing in place of
// what it asked.

import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { DOCK_APP } from "./origin";

/** The pages of the network's own that may name the app a channel is the view of: the dock's. */
const SHELLS: ReadonlySet<string> = new Set([DOCK_APP]);

const APP = appNamePattern;
const isApp = (name: unknown): name is string => typeof name === "string" && APP.test(name) && !name.startsWith("x-");

/**
 * The app a channel is the view of: for a request that names none, the
 * app of the origin that posted, with no mark, as for every page. For one
 * that names a view: that app, IF the origin's app is the dock's;
 * undefined (the request is refused) from every other origin, and for a
 * name that cannot be an app's.
 */
export const viewOf = (originApp: string, named: unknown): { app: string; shell: string | undefined } | undefined => {
    if (named === undefined) return { app: originApp, shell: undefined };
    if (!SHELLS.has(originApp) || !isApp(named)) return undefined;
    return { app: named, shell: originApp };
};

/** Whether `shell` (a channel's or a claim's) is the mark of a page that may speak for an app it names. */
export const isShell = (shell: unknown): shell is string => typeof shell === "string" && SHELLS.has(shell);
