// The figures of "Extend good will" (welcome.html): what a new account is
// shown before it offers the account that invited it good will in return.
// Nothing here touches the page or the chain, so that it is tested alone.
import { decimal, units } from "./money.mjs";

/** The denomination an invite's favor is recorded in (the service's `INVITE_SYMBOL`). */
export const SYMBOL = "PSI";

/**
 * What is offered when no favor of the inviter's is on record between the two accounts: the screen then has no
 * figure of the chain to return "the same" of, and offers this. With a favor on record the offer is that favor's
 * amount, and this is not used.
 */
export const DEFAULT_OFFER = "200";

/**
 * `shown`: the favor the inviter showed this account, as Favor has it between the two in `SYMBOL` (the balance in
 * the inviter's favor; "0", empty or absent: none on record). `extended`: what this account already extends the
 * inviter there ("0", empty or absent: nothing).
 *
 * - `shown`: that favor, or null: none on record, and NO FIGURE IS MADE UP for it (the line is not drawn).
 * - `offer`: the good will to extend: the same as was shown, else `DEFAULT_OFFER`.
 * - `back`: how much can then flow back to the inviter through the two: first the favor returning, then the good will.
 * - `already`: what is extended already, or null. Then there is nothing to offer here.
 */
export function figures(shown, extended) {
    const favor = shown && units(shown) > 0n ? decimal(units(shown)) : null;
    const offer = favor ?? DEFAULT_OFFER;
    const already = extended && units(extended) > 0n ? decimal(units(extended)) : null;
    return { shown: favor, offer, back: decimal(units(favor ?? "0") + units(offer)), already };
}
