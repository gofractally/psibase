import { useQuery } from "@tanstack/react-query";

import { callWallet } from "@/lib/plugin";
import { zTokenStats } from "@/lib/stats";

/**
 * A token's public totals, read when a page that shows them opens and
 * when the window is looked at again: they change with every transfer
 * and nothing tells a page of each change.
 */
export const useTokenStats = (tokenId: number | undefined) =>
    useQuery({
        queryKey: ["tokenStats", tokenId],
        enabled: tokenId !== undefined,
        staleTime: 0,
        retry: false,
        queryFn: async () =>
            zTokenStats.nullish().parse(await callWallet("token_stats", { id: tokenId })) ?? null,
    });
