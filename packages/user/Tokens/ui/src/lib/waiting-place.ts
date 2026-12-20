// THE PLACE OF ONE WAITING TRANSFER in the wallet's page: /waiting/<its
// number>, the number in decimal digits as the page holds a tag
// (lib/addresses.ts) and as a token's own screen is addressed
// (/token/<its number>). It is where a press on a notice of the wallet's
// badge goes: the client plugin's `show::badge_place` writes the same
// address (keep the two the same; lib/badge-home.test.ts holds what the
// plugin says to this route). The screen is pages/waiting.tsx.
import type { Tag } from "./addresses";

/** The route, under the page's layout. */
export const WAITING_ROUTE = "waiting/:id";

/** The address of the waiting transfer `tag`. */
export const waitingPlace = (tag: Tag) => `/waiting/${tag}`;
