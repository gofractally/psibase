import {
    type InfiniteData,
    useInfiniteQuery,
    useQueryClient,
} from "@tanstack/react-query";
import { useEffect } from "react";

import { mergeHead } from "@/lib/history-merge";
import { type ActivityRow, first } from "@/lib/plugin";
import QueryKey from "@/lib/query-keys";
import { walletPlugin } from "@/lib/wallet-plugin";

import { walletStore } from "./use-wallet";

export const ACTIVITY_PAGE_SIZE = 25;

export type ActivityItem = { cursor: string; row: ActivityRow };
export type ActivityPage = { items: ActivityItem[]; next: string };

const readPage = async (
    tokenId: number,
    fuelUse: boolean,
    after: string,
): Promise<ActivityPage> => {
    const got = await walletPlugin().call("activity", {
        token: tokenId,
        address: null,
        fuel_use: fuelUse,
        page: first(ACTIVITY_PAGE_SIZE, after || null),
    });
    return {
        items: got.edges.map(({ cursor, node }) => ({ cursor, row: node })),
        next: got.pageInfo.hasNextPage ? got.pageInfo.endCursor : "",
    };
};

/**
 * The user's movements as the plugin words them, newest first, a page at
 * a time going back; `tokenId` 0 is every token. `fuelUse`: with what the
 * user's own fuel was used for, which is left out otherwise.
 *
 * It is never read on a timer or on focus. When the plugin says the
 * history has new entries (`history_changed`), the first page is read
 * again and what is new is put in front of what is shown; the pages
 * already read going back are kept. (The plugin answers a history read as
 * of a block no older than its own tables, so one read has it.)
 */
export const useActivity = (user: string, tokenId: number, fuelUse = false) => {
    const queryClient = useQueryClient();
    const queryKey = QueryKey.activity(user, tokenId, fuelUse);

    useEffect(() => {
        const key = QueryKey.activity(user, tokenId, fuelUse);
        let turn = 0;
        return walletStore().onHistory(async () => {
            // Not read yet: its own first read has what is new.
            if (queryClient.getQueryData(key) === undefined) return;
            const mine = ++turn;
            try {
                const fresh = await readPage(tokenId, fuelUse, "");
                if (mine !== turn) return;
                queryClient.setQueryData<InfiniteData<ActivityPage, string>>(
                    key,
                    (old) => mergeHead(old, fresh),
                );
            } catch (error) {
                // The list stays as it is; the next change reads again.
                console.warn("The history could not be read again:", error);
            }
        });
    }, [queryClient, user, tokenId, fuelUse]);

    return useInfiniteQuery({
        queryKey,
        queryFn: ({ pageParam }) => readPage(tokenId, fuelUse, pageParam),
        initialPageParam: "",
        getNextPageParam: (last) => last.next || undefined,
        staleTime: Infinity,
        gcTime: 0,
        refetchOnWindowFocus: false,
        refetchOnReconnect: false,
    });
};
