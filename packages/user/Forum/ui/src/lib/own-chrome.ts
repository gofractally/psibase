// WHAT OF THE ACCOUNT THIS PAGE DRAWS ITSELF, and where.
//
// On a page of its own (the top of its tab) Forum shows who is signed in
// and, to a visitor, a "Sign in" button: the round is the network's, made
// by leaving this page for the sign-in page and coming back.
//
// INSIDE ANOTHER PAGE (the dock, `home.<network>`) IT SHOWS NEITHER. The
// account there is the dock's: one account for every app, shown once, in
// the dock's own header, and every round is the dock's, at the top. A
// "Sign in" of Forum's own there is wrong twice: it says nobody is signed
// in under a header that names the account, and its press can go nowhere
// (a frame cannot leave for the sign-in page; the dock only opened its
// account sheet for it). If the dock's account cannot act here, saying so
// and offering the one press is the dock's (Home ui/src/desk.ts `parted`).
// The account menu hides itself in the dock (`data-dock-hide`); the button
// was not marked, and was seen under a signed-in dock on 2026-12-10.
//
// Whether the page is at the top of its tab is the browser's word
// (common-lib `ownsTab`), never a message's.

/**
 * WHETHER THIS PAGE DRAWS A HEADER OF ITS OWN: only at the top of its own tab. Inside the dock there is ONE bar, the
 * dock's (the network, which app is open, the account), and an app in its frame draws none: a second strip under it
 * is the "double top bar". What the header held moves into the page itself: the way to every community and the
 * community's sections are at the top of the side list (on a phone: the community's name as the first line of the
 * page, and the sections as a tab bar at the bottom of the frame); the notifications are beside them.
 */
export const ownHeader = (ownTab: boolean): boolean => ownTab;

/** What the right end of the bar shows: nothing yet, nothing here, the account's menu, or the way to sign in. */
export type OwnChrome = "none" | "menu" | "sign-in";

/** `user`: the account; "": nobody; undefined: not known yet. `ownTab`: this page is the top of its tab. */
export const ownChrome = (user: string | undefined, ownTab: boolean): OwnChrome => {
    if (user === undefined) return "none";
    if (user) return "menu";
    return ownTab ? "sign-in" : "none";
};
