import { useQuery } from "@tanstack/react-query";

import QueryKey from "@/lib/query-keys";
import { z } from "zod";

import { zPluginToken } from "@/lib/groups";
import { callWalletAs } from "@/lib/plugin";
import { zHolderStanding } from "@/lib/schemas";
import { noteTokens } from "@/lib/wallet";

/** Where the user stands with one token, as the plugin answers it. */
const zAcceptance = z.object({
    token: zPluginToken,
    accepted: z.boolean(),
    standing: zHolderStanding,
    refused: z.boolean(),
});

/**
 * Where the signed-in user stands with a token, read from the chain: has
 * it accepted the token, did the issuer approve or reject it in advance,
 * and the token with its issuer and what the issuer may do. Asked when a
 * page is about to offer the token's acceptance (`enabled`), each time.
 */
export const useAcceptance = (user: string, tokenId: number, enabled = true) =>
    useQuery({
        queryKey: QueryKey.acceptance(user, tokenId),
        enabled,
        // What it says is what an acceptance is about to be judged by.
        staleTime: 0,
        retry: false,
        queryFn: async () => {
            const found = zAcceptance.parse(
                await callWalletAs(user, "acceptance_state", { token: tokenId }),
            );
            noteTokens([found.token]);
            return found;
        },
    });
