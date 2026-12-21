import { useMemo } from "react";

import { ownNamesQuery } from "@/generated/ownNames.pql";
import { tokenListQuery } from "@/generated/tokenList.pql";
import { written } from "@/lib/live";
import { callWalletAs } from "@/lib/plugin";
import { zTokenList } from "@/lib/token-list";

import { useLiveQuery } from "./use-live-query";

// THE PERSON'S OWN LIST OF THEIR TOKENS (gofractally/psibase#2848) is the
// wallet's client plugin's: two LIVE QUERIES (src/queries: `tokenList`,
// `ownNames`), each answered again by the plugin when the person changes
// a name, the order or the groups, and five calls that change them. What
// they change is kept ON THIS DEVICE by the plugin (its kept tables, by
// the account's number): nothing here is put in the page's own storage,
// and none of it is a transaction.

/**
 * The user's tokens as the person arranged them. `search`: what they
 * typed to find a token (empty: the whole list). What was shown stays
 * while the answer for what was typed next is on its way.
 */
export const useTokenList = (user: string | null | undefined, search = "") =>
    useLiveQuery(
        "tokenList",
        tokenListQuery,
        user ? { search } : undefined,
        user ?? null,
        (data) => (data.tokenList ? zTokenList.parse(written(data.tokenList)) : undefined),
        "your tokens",
    );

/** The person's own name for one token; empty: they gave it none. */
export const useOwnName = (user: string, tokenId: number | undefined) =>
    useLiveQuery(
        "ownNames",
        ownNamesQuery,
        tokenId !== undefined && user !== "" ? { tokens: [tokenId] } : undefined,
        user,
        (data) => (data.ownNames ? (data.ownNames[0] ?? "") : undefined),
    );

/**
 * What a person does to their list, as the account the page shows. Each
 * answers when the plugin has kept it; the open lists are answered again
 * by themselves. A refusal is the plugin's, in its words.
 */
export const useArrange = (user: string) =>
    useMemo(
        () => ({
            /** Gives a token a name of the person's own; empty: takes it away. */
            name: (token: number, name: string) =>
                callWalletAs(user, "name_token", { token, name }),
            /** Moves a token to just before another, or just after it. */
            move: (token: number, beside: number, after: boolean) =>
                callWalletAs(user, "move_token", { token, beside, after }),
            /** Moves an issuer's group one place up, or down. */
            moveIssuer: (issuer: string, down: boolean) =>
                callWalletAs(user, "move_issuer", { issuer, down }),
            /** Groups the list by issuer, or lists every token in one order. */
            byIssuer: (on: boolean) => callWalletAs(user, "group_by_issuer", { on }),
            /** Folds an issuer's group away, or opens it. */
            fold: (issuer: string, folded: boolean) =>
                callWalletAs(user, "fold_issuer", { issuer, folded }),
        }),
        [user],
    );
