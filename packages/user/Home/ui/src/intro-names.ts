// WHAT THE ACCOUNTS ON A CONNECTION TO THE INTRODUCER ARE CALLED, for the connection's own resolver (intro-codec.ts
// `resolvedIntroCodec`): asked of the accounts app's client plugin through the dock's hooks (hooks.ts
// `accountNames`). THE PAGE SENDS NO REQUEST FOR IT, and writes no query: the plugin has its host say the names.
import type { AccountLookup } from "../../../../shared-ui/lib/account-resolver";
import { type Who, mayAskApps } from "./asks";
import type { HomeHooks } from "./hooks";
import { asked } from "./watch";

/** Why a connection's names are not asked any more: it was made for an account that is no longer the one signed in. */
const ACCOUNT_CHANGED = "the account has changed";

/**
 * THE LOOKUP OF ONE CONNECTION, made for the account `as`: the names of the numbers it is handed, as the accounts
 * plugin first answers them (one entry for each, in order; null: no name is registered for that number, which the
 * resolver takes for nobody's identity).
 * ONLY WHILE `as` IS STILL WHO IS SIGNED IN: for another account, for a visitor, and before it is known who is
 * there, it fails (`ACCOUNT_CHANGED`) and NOTHING IS ASKED: no query is opened.
 * THAT THE NAMES COULD NOT BE ASKED IS A FAILURE, never "no name": however the watch fails (the plugin's failure or
 * the field's, what was asked for changed under it, no answer in the time given) the lookup rejects, in the words
 * it came with.
 * `until`: the time ONE asking is given (a signal that runs out, made when it is asked; no clock is started here).
 * Run out before the plugin answered, the query is let go of (watch.ts `asked`).
 */
export const introNames =
    (of: { as: string; who: () => Who; names: HomeHooks["accountNames"]; until: () => AbortSignal }): AccountLookup =>
    async (ids) => {
        const who = of.who();
        if (!mayAskApps(who) || who !== of.as) throw new Error(ACCOUNT_CHANGED);
        return asked(of.names(ids), of.until());
    };
