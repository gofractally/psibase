// ONLY AN APP THE PERSON HAS INSTALLED IS OPENED IN THE DOCK (README,
// decision 45; the owner, 2026-12-12: an outside link "may only open your
// installed app or direct you to the app store, after install it can
// redirect you to the link's destination"). Nothing here touches the page,
// so that it is tested without a browser. Who calls it: main.ts, `show` and
// "carried".
//
// WHY. Opening an app in the dock lets it run as the person (decision 2;
// Supervisor `seedFromDock`): its page is framed at once, entered as the
// dock's account with no round, its own service's actions are signed
// unasked, and a record on the device then enters it at its own address
// too. An ADDRESS is not the person's word: any page on the web can send a
// browser to `home.<network>/@<app>/<path>?<query>#<fragment>` by a link, a
// redirect or a window it opens, and anybody may list an app in the store.
// Installing an app (adding it in the store; the network's pre-added apps
// are installed for everybody) IS the person's word. So:
//
//   - an app in the account's own list opens at the place asked for, as
//     before, with no press;
//   - an app the store lists that is NOT in the account's list is not
//     framed, not entered and told nothing. The dock shows THAT APP'S PAGE
//     IN THE APP STORE, and keeps where the person was going (`Carried`)
//     in its own memory, saying it as text in a line of its own over the
//     store's page. If the person adds the app there, the dock reads the
//     account's list again from the chain and, finding the app it was
//     keeping the place for, goes on to it. Nothing the store's page says
//     names the destination: the dock compares its own record with the
//     account's list;
//   - an account the store does not list gets the dock's plain line, as
//     before.
//
// The same for every way an app is asked for: the tab's address, Back and
// Forward, a row of the dock's own, and another app's page (`dock.open`, a
// link). There is no "try before adding".
import { KEYS_APP } from "./desk";
import { STORE_APP, storePage } from "./store";

/** The dock's own two: the store (what the dock's list is read from) and "Account & keys". They are in nobody's list and need no installing. */
export const isOwn = (app: string): boolean => app === STORE_APP || app === KEYS_APP;

/** Whether the dock may make a frame for `app`: it is in the account's own list as the store says it (`inDock`), or it is one of the dock's own two. */
export const mayFrame = (app: { app: string; inDock: boolean }): boolean => app.inDock || isOwn(app.app);

/**
 * WHETHER ANOTHER APP'S APPROVAL PAGE IS PUT ON TOP of the app in front (main.ts `ask`; the supervisor said that
 * `app`'s plugin needs the person's decision for a call of `askerApp`'s page). One at a time, only for the app in
 * front whose page is loaded, and ONLY A PAGE OF AN APP THE DOCK MAY FRAME (`mayFrame`): the approval page is a frame
 * of that app directly under the dock, entered as the account like any other, so the same rule holds for it. An app
 * the store lists that the person has NOT added gets no page here whichever installed app asks for it: the call is
 * answered with that app's own refusal (review 3, "the approval page is a door around the gate").
 */
export const mayPutOnTop = (
    asked: { app: string; askerApp: string },
    now: { asking: boolean; active: string | undefined; loaded: (app: string) => boolean; mayShow: (app: string) => boolean },
): boolean => !now.asking && asked.askerApp === now.active && now.loaded(asked.askerApp) && now.mayShow(asked.app);

/** Where the person was going when the dock took them to the store instead: the dock's own record, never anything a page said. */
export type Carried = {
    /** The app that is not installed. */
    app: string;
    /** The place in it that was asked for. */
    path: string;
    /** The app whose page asked for it; undefined: the tab's address, or a row of the dock's own. */
    asker?: string;
};

/**
 * Whether the store's page is still at the listing of `app` (its own page of that app, with whatever it adds after
 * it). When the person goes elsewhere in the store, the place the dock was keeping is let go.
 */
export const atListing = (route: string, app: string): boolean => {
    const page = storePage(app);
    return route === page || ["/", "?", "#"].some((next) => route.startsWith(`${page}${next}`));
};

/**
 * WHETHER TO GO ON to what was kept: the account's list, read again from the store, now has exactly the app the
 * dock was keeping the place for, the store is still what is in front, and the account is the one it was kept for.
 */
export const mayGoOn = (carried: (Carried & { who: string }) | undefined, now: { who: string | null; active: string | undefined; inDock: (app: string) => boolean }): carried is Carried & { who: string } =>
    !!carried && carried.who === now.who && now.active === STORE_APP && now.inDock(carried.app);

/** The most of an address the dock's line shows. */
export const MAX_SHOWN_PATH = 160;

/**
 * THE ADDRESS ASKED FOR, AS TEXT a person can read and nothing can dress up: exactly what would be sent to the app
 * (never decoded: `%2e%2e` stays that), with anything that is not a plain printable ASCII character written as its
 * percent form (no letter of another script that looks like a Latin one, no character that turns the line round),
 * and cut to a length with the cut said.
 */
export const shownPath = (path: string): string => {
    let text = "";
    for (const c of path) text += /^[\x21-\x7e]$/.test(c) ? c : c === " " ? "%20" : safeEncode(c);
    return text.length > MAX_SHOWN_PATH ? `${text.slice(0, MAX_SHOWN_PATH)}… (${text.length} characters)` : text;
};
const safeEncode = (c: string) => {
    try {
        return encodeURIComponent(c);
    } catch {
        // (Half of a pair: no character at all.)
        return "%EF%BF%BD";
    }
};

/** The dock's line over the store's page. `name`: the listing's name ("": not known); `asker`: the NAME of the app that asked. Every word is set as text. */
export const carriedWords = (at: { app: string; path: string; name: string; asker?: string }): { said: string; then: string; where: string; no: string } => {
    // (The account is always said, whatever the listing calls itself: two apps can share a name, never an account.)
    const name = at.name && at.name !== at.app ? `${at.name} (@${at.app})` : `@${at.app}`;
    return {
        said: at.asker ? `${at.asker} wants to open ${name}, which is not one of your apps.` : `You were sent to ${name}, which is not one of your apps.`,
        then: "Nothing of it has been loaded. If you add it here, it opens at",
        where: shownPath(at.path),
        no: "Not now",
    };
};

/** Signed out, at an app's address: what the dock says of where the person was going, under "Sign in". */
export const signInFirst = (at: { app: string; path: string }): string => `You were going to @${at.app}, at ${shownPath(at.path)}. Sign in first.`;
