import { useQuery } from "@tanstack/react-query";

import { callWallet } from "@/lib/plugin";
import { zTokenStats } from "@/lib/stats";

/**
 * A token's public totals, read when a page that shows them opens
 * (`staleTime: 0`) and not again while it stays open: they change with
 * every transfer and nothing tells a page of each change. (A return to
 * the window is no longer a read: gofractally/psibase#2583. What is shown
 * is as old as the page's opening until the totals come with a block
 * stamp or as a live query.)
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
