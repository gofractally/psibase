import { useQuery } from "@tanstack/react-query";
import { z } from "zod";

import QueryKey from "@/lib/query-keys";
import { zOwnedToken, zTokenInfo } from "@/lib/schemas";

import { callPluginFunction, tokens2 } from "@shared/lib/plugins";

/** A token's public details, for a token the wallet does not hold. */
export const useToken = (tokenId: number | undefined, enabled = true) =>
    useQuery({
        queryKey: QueryKey.token(tokenId),
        enabled: enabled && tokenId !== undefined,
        queryFn: async () =>
            zTokenInfo
                .nullish()
                .parse(
                    await callPluginFunction(tokens2.queries.token, [tokenId!]),
                ) ?? null,
    });

/**
 * The tokens the signed-in user owns (may mint, recall, configure), and
 * those whose ownership waits for the user to accept it.
 */
export const useOwnedTokens = (user: string) =>
    useQuery({
        queryKey: QueryKey.ownedTokens(user),
        queryFn: async () =>
            z
                .array(zOwnedToken)
                .parse(
                    await callPluginFunction(tokens2.queries.ownedTokens, []),
                ),
    });
