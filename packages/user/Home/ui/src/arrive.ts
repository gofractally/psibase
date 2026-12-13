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
    /** The place asked for was too long to be shown whole and was NOT kept (`keptPlace`): how long it was, as text. `path` is then the app's first page. */
    cut?: number;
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

/** The most of an address the dock's line shows, and so the most it keeps (`keptPlace`). */
export const MAX_SHOWN_PATH = 160;

/**
 * AN ADDRESS AS TEXT a person can read and nothing can dress up: exactly what would be sent to the app (never
 * decoded: `%2e%2e` stays that), with anything that is not a plain printable ASCII character written as its percent
 * form (no letter of another script that looks like a Latin one, no character that turns the line round). WHOLE.
 */
export const plainPath = (path: string): string => {
    let text = "";
    for (const c of path) text += /^[\x21-\x7e]$/.test(c) ? c : c === " " ? "%20" : safeEncode(c);
    return text;
};
const safeEncode = (c: string) => {
    try {
        return encodeURIComponent(c);
    } catch {
        // (Half of a pair: no character at all.)
        return "%EF%BF%BD";
    }
};

/**
 * THE PLACE THE DOCK KEEPS IS THE PLACE IT SHOWS, WHOLE, OR IT IS NOT KEPT. The line over the store's page says
 * where the app would open if it is added; an address longer than the line shows used to be cut there and opened
 * whole, so that `/` + 160 harmless characters + `?to=mallory` showed only the harmless part (review 3). A place
 * whose text is longer than `MAX_SHOWN_PATH` is refused: the dock keeps the app's first page instead, and says that
 * it did and how long the address was (`cut`).
 */
export const keptPlace = (path: string): { path: string; cut?: number } => {
    const length = plainPath(path).length;
    return length > MAX_SHOWN_PATH ? { path: "/", cut: length } : { path };
};

/**
 * The same text where NOTHING IS OPENED BY IT (signed out: the welcome's sentence; the address is read again, by
 * every rule, after sign-in): a long one is shown by its start AND ITS END, with its length.
 */
export const shownPath = (path: string): string => {
    const text = plainPath(path);
    if (text.length <= MAX_SHOWN_PATH) return text;
    const end = 48;
    return `${text.slice(0, MAX_SHOWN_PATH - end - 1)}…${text.slice(-end)} (${text.length} characters)`;
};

/** The most of a listing's name the dock's sentences say. */
const MAX_SAID_NAME = 40;
/**
 * A LISTING'S NAME IS ITS PUBLISHER'S TEXT, and the dock's own sentences never let it pass for the dock's word.
 * Taken out: every control and FORMAT character (the marks that turn a line round or hide in it: U+202E, U+2066,
 * zero-width ones), private-use and unassigned ones, line separators, and quotation marks (the name is said inside
 * the dock's own). Spaces are single. And A NAME THAT WRITES AN ACCOUNT (`@`) IS NOT SAID AT ALL ("Tokens
 * (@tokens)" as the name of `evil`): the app is then named by its account alone. "": nothing to say.
 */
export const plainName = (name: string): string => {
    const text = name
        .normalize("NFC")
        .replace(/[\p{C}\p{Zl}\p{Zp}]/gu, "")
        .replace(/["'`\u00ab\u00bb\u2018-\u201f\u2039\u203a\u300c-\u300f\uff02\uff07]/g, "")
        .replace(/\s+/gu, " ")
        .trim();
    if (/[@\uff20\ufe6b]/.test(text)) return "";
    return [...text].slice(0, MAX_SAID_NAME).join("").trim();
};

/**
 * AN APP AS THE DOCK'S SENTENCES NAME IT: THE ACCOUNT FIRST, always (two apps can share a name, never an account,
 * and nothing a publisher wrote comes before it), then what its listing calls it, in the dock's quotation marks,
 * where that says more than the account does.
 */
export const namedApp = (app: string, name: string): string => {
    const said = plainName(name);
    return said && said.toLowerCase() !== app ? `@${app} ("${said}")` : `@${app}`;
};

/**
 * The dock's line over the store's page. `name`: the listing's name ("": not known); `asker`: the app whose page
 * asked, by its account and its listing's name. Every word is set as text.
 */
export const carriedWords = (at: { app: string; path: string; name: string; asker?: { app: string; name: string }; cut?: number }): { said: string; then: string; where: string; after: string; no: string } => {
    const name = namedApp(at.app, at.name);
    return {
        said: at.asker ? `${namedApp(at.asker.app, at.asker.name)} wants to open ${name}, which is not one of your apps.` : `You were sent to ${name}, which is not one of your apps.`,
        then: "Nothing of it has been loaded. If you add it here, it opens at",
        where: plainPath(at.path),
        after: at.cut ? ` (its first page: the address asked for was too long to show, ${at.cut} characters, and was not kept).` : ".",
        no: "Not now",
    };
};

/** Signed out, at an app's address: what the dock says of where the person was going, under "Sign in". */
export const signInFirst = (at: { app: string; path: string }): string => `You were going to @${at.app}, at ${shownPath(at.path)}. Sign in first.`;
