// WHAT OF ITS CHROME THE WALLET DRAWS ITSELF, and where.
//
// Inside the dock (`home.<network>`) there is ONE bar across the top, the
// dock's: the network, which app is open, the account. A page in its frame
// draws no strip of its own under it (Supervisor/DOCK-APPS.md, section 3).
// What the wallet's header held is in the page there: its four places at
// the top of the side list (on a phone: a tab bar at the bottom of the
// frame), and whether the wallet is live beside them.
//
// At its own address (the top of its tab) the wallet keeps its header: the
// network's mark, whether the wallet is live, the account.
//
// Whether the page is the top of its tab is the browser's word (common-lib
// `ownsTab`), never a message's.

/** Whether this page draws a header of its own: only at the top of its own tab. */
export const ownHeader = (ownTab: boolean): boolean => ownTab;
