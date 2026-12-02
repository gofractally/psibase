import { useQuery } from "@tanstack/react-query";

import QueryKey from "@/lib/query-keys";
import { zOwnedTokens, zTokenInfo } from "@/lib/schemas";
import { TOKEN_NAME_PATTERN, followsToken, noteTokens } from "@/lib/wallet";

import { callPluginFunction, tokens2 } from "@shared/lib/plugins";

const fetchToken = async (tokenId: number) => {
    const token =
        zTokenInfo
            .nullish()
            .parse(await callPluginFunction(tokens2.queries.token, [tokenId])) ??
        null;
    if (token) noteTokens([token]);
    return token;
};

/** A token's public details, for a token the wallet does not hold. */
export const useToken = (tokenId: number | undefined, enabled = true) =>
    useQuery({
        queryKey: QueryKey.token(tokenId),
        enabled: enabled && tokenId !== undefined,
        queryFn: () => fetchToken(tokenId!),
    });

/**
 * The token a person named, by its symbol ("cfe") or its number ("3",
 * "#3"); `null` if there is none. Nothing is asked until the text has the
 * form of one or the other.
 */
export const useFoundToken = (name: string) => {
    const text = name.trim().toLowerCase();
    return useQuery({
        queryKey: QueryKey.tokenNamed(text),
        enabled: TOKEN_NAME_PATTERN.test(text),
        queryFn: async () => {
            const token =
                zTokenInfo
                    .nullish()
                    .parse(
                        await callPluginFunction(tokens2.queries.findToken, [
                            text,
                        ]),
                    ) ?? null;
            if (token) noteTokens([token]);
            return token;
        },
    });
};

/**
 * Reads the symbols of tokens the wallet does not mention (a history
 * entry of a token the user no longer holds), so that they are named as
 * every other token is. They are read each time: a symbol can be taken
 * off a token and put on another, and nothing tells this page when that
 * happens to a token outside the wallet. A token that cannot be read
 * keeps the name it had.
 */
export const nameTokens = async (tokenIds: readonly number[]) => {
    const others = [...new Set(tokenIds)].filter((id) => !followsToken(id));
    await Promise.all(
        others.map((id) => fetchToken(id).catch(() => undefined)),
    );
};

/**
 * The tokens the signed-in user owns (may mint, recall, configure), and
 * those whose ownership waits for the user to accept it. `enabled` false
 * holds the question back (see `Issued` in the layout for why one would).
 */
export const useOwnedTokens = (user: string, enabled = true) =>
    useQuery({
        queryKey: QueryKey.ownedTokens(user),
        enabled,
        queryFn: async () => {
            const owned = zOwnedTokens.parse(
                await callPluginFunction(tokens2.queries.ownedTokens, []),
            );
            noteTokens(owned.tokens.map((o) => o.token));
            return owned;
        },
    });
