// "ACCEPT ALL" (gofractally/psibase#2549): which of the transfers that wait
// the one button covers, and its words. One piece for both places a
// waiting transfer is shown (Activity, and a token's own screen).
//
// What is ACCEPTED is the plugin's to say: `accept_all` takes the rows it
// holds at that moment and its form names them. These two functions only
// decide whether the button is there and what it says, from the same
// wallet the page shows; they read what the plugin answered and ask
// nothing.
import type { PendingTransfer, Wallet } from "./schemas";

import { acceptedIn } from "./wallet";

/**
 * The most one transaction accepts: the plugin's `ACCEPT_ALL_MOST`
 * (client-plugin/api/src/lib.rs, where the reason is; a test holds the
 * two equal).
 */
export const ACCEPT_ALL_MOST = 16;

/**
 * The transfers `accept_all` would take, in the order they are listed:
 * sent to `user`, not frozen, not already in a transaction (the plugin's
 * `settling`), and of a token the user has accepted. A first payment of a
 * token is never one: it is accepted with the token's terms, by itself.
 * `tokenId`: one token's only (that token's own screen).
 */
export const acceptable = (
    wallet: Wallet,
    user: string,
    tokenId?: number,
): PendingTransfer[] =>
    wallet.pending.filter(
        (p) =>
            p.debitor === user &&
            !p.frozen &&
            !p.settling &&
            (tokenId === undefined || p.tokenId === tokenId) &&
            acceptedIn(wallet, p.tokenId),
    );

/**
 * THE VERB OF THE SCREEN THE BUTTON IS ON: the one its rows use. Activity's
 * rows say "Accept"; a token's own screen's say "Claim".
 */
export type AcceptAllVerb = "Accept" | "Claim";

/**
 * The button's words for `eligible` such transfers, with the screen's
 * verb; `undefined`: no button (none, or one, which its own row takes).
 */
export const acceptAllLabel = (
    eligible: number,
    verb: AcceptAllVerb = "Accept",
    most: number = ACCEPT_ALL_MOST,
): string | undefined =>
    eligible < 2
        ? undefined
        : eligible > most
          ? `${verb} the first ${most} of ${eligible}`
          : `${verb} all (${eligible})`;
