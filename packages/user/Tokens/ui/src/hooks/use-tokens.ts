import { useMemo } from "react";

import { findTokenQuery } from "@/generated/findToken.pql";
import { issuedTokensQuery } from "@/generated/issuedTokens.pql";
import { tokenQuery } from "@/generated/token.pql";
import { tokensQuery } from "@/generated/tokens.pql";
import { TOKEN_NAME_PATTERN, followsToken, noteTokens } from "@/lib/wallet";

import { tokenOfAnswer } from "./use-live-wallet";
import { useLiveQuery } from "./use-live-query";

// A TOKEN'S DETAILS ARE THE CLIENT PLUGIN'S TO ANSWER, as live queries
// (src/queries): what the wallet mentions comes with the wallet; any other
// token is asked for by its number (one, or several in one query) or by
// what a person typed. Every answer that carries token details is noted
// (lib/wallet.ts), so that a token can be named from its number alone.

/** A token of an answer, noted; null where the answer has none. */
const noted = (token: unknown) => {
    if (token === null || token === undefined) return null;
    const read = tokenOfAnswer(token);
    noteTokens([read]);
    return read;
};

/** A token's public details, for a token the wallet does not hold; null: there is none. */
export const useToken = (tokenId: number | undefined, enabled = true) =>
    useLiveQuery(
        "token",
        tokenQuery,
        enabled && tokenId !== undefined ? { id: tokenId } : undefined,
        null,
        (data) => noted(data.token),
    );

/**
 * The token a person named, by its number ("3", "#3") or by what it is
 * called ("psi", "alice.gold", "alice.#7"); `null` if there is none.
 * Nothing is asked until the text has one of the forms.
 */
export const useFoundToken = (name: string) => {
    // (As typed: the plugin reads capitals as small letters.)
    const text = name.trim();
    return useLiveQuery(
        "findToken",
        findTokenQuery,
        TOKEN_NAME_PATTERN.test(text) ? { name: text } : undefined,
        null,
        (data) => noted(data.findToken),
    );
};

/**
 * Has the labels of tokens the wallet does not mention read (a history
 * entry of a token the user no longer holds), so that they are named as
 * every other token is: ONE query for all of them, answered in the order
 * asked, a number that is no token's null at its place. A token that
 * cannot be read keeps the name it had. Returns the count of tokens that
 * were named, which changes when a name arrives (what shows a name is
 * drawn again then).
 */
export const useNamedTokens = (tokenIds: readonly number[]): number => {
    const ids = useMemo(
        () => [...new Set(tokenIds)].filter((id) => !followsToken(id)).sort((a, b) => a - b),
        [tokenIds],
    );
    const named = useLiveQuery(
        "tokens",
        tokensQuery,
        ids.length > 0 ? { ids: ids.slice(0, 100) } : undefined,
        null,
        (data) => (data.tokens ? data.tokens.filter((token) => noted(token) !== null).length : undefined),
    );
    return named.data ?? 0;
};

/**
 * The tokens the signed-in user issues (may mint, take, freeze,
 * configure): those it created. `enabled` false holds the question back
 * (see `Issued` in the layout for why one would).
 *
 * The list is the client plugin's own table, which the plugin changes
 * when the chain's events say so (a token the user created is put into it
 * when the events of its block have come, which is AFTER the command that
 * created it was answered). It is a live query: the plugin answers it
 * again when the list changed, and nothing here asks again.
 */
export const useIssuedTokens = (user: string, enabled = true) =>
    useLiveQuery("issuedTokens", issuedTokensQuery, enabled && user !== "" ? {} : undefined, user, (data) => {
        if (!data.issuedTokens) return undefined;
        const issued = {
            tokens: data.issuedTokens.edges.map((edge) => tokenOfAnswer(edge.node)),
            more: data.issuedTokens.pageInfo.hasNextPage,
        };
        noteTokens(issued.tokens);
        return issued;
    });
