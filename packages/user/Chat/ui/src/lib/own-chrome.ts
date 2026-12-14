// WHAT OF THE ACCOUNT THIS PAGE DRAWS ITSELF, and where (as Forum's
// lib/own-chrome.ts decided it for every app in the dock).
//
// INSIDE THE DOCK (`home.<network>`) THERE IS ONE BAR, the dock's: the
// network, which app is open, the account. An app in its frame draws no
// header and no "Sign in" of its own: a second strip under the dock's is
// the "double top bar", and a frame cannot leave for the sign-in page
// anyway. Chat's navigation is in its page: at the top of the list on a
// wide frame, at the bottom of the frame on a phone (pages/shell.tsx).
//
// ON A PAGE OF ITS OWN (the top of its tab) one thin line says which app
// this is and who is signed in, and the screen for nobody signed in has
// the button that leaves for the network's sign-in page (pages/gate.tsx).
//
// Whether the page is at the top of its tab is the browser's word
// (common-lib `ownsTab`), never a message's.

/** Whether this page draws a header of its own: only at the top of its own tab. */
export const ownHeader = (ownTab: boolean): boolean => ownTab;
