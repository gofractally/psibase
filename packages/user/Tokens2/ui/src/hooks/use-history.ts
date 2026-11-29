import {
    type InfiniteData,
    type QueryClient,
    useInfiniteQuery,
} from "@tanstack/react-query";

import { mergeHead } from "@/lib/history-merge";
import QueryKey from "@/lib/query-keys";
import { type ActivityPage, zActivityPage } from "@/lib/schemas";

import { callPluginFunction, tokens2 } from "@shared/lib/plugins";

export const HISTORY_PAGE_SIZE = 25;

const fetchPage = async (tokenId: number, after: string) =>
    zActivityPage.parse(
        await callPluginFunction(tokens2.queries.history, [
            tokenId,
            HISTORY_PAGE_SIZE,
            after,
        ]),
    );

/**
 * The user's history, newest first; `tokenId` 0 is every token.
 *
 * It is never refetched on a timer or on focus. `refreshHistoryHead` puts
 * new entries in front when the live wallet shows that something moved.
 */
export const useHistory = (user: string, tokenId: number) =>
    useInfiniteQuery({
        queryKey: QueryKey.history(user, tokenId),
        queryFn: ({ pageParam }) => fetchPage(tokenId, pageParam),
        initialPageParam: "",
        getNextPageParam: (last) => last.next || undefined,
        staleTime: Infinity,
        refetchOnWindowFocus: false,
        refetchOnReconnect: false,
    });

/**
 * Reads the first page again for each history list on screen and puts the
 * new entries in front. Lists that are not on screen are dropped, and are
 * read when they are next shown.
 */
export async function refreshHistoryHead(
    queryClient: QueryClient,
    user: string,
): Promise<void> {
    const queries = queryClient
        .getQueryCache()
        .findAll({ queryKey: QueryKey.historyOf(user) });
    for (const query of queries) {
        const key = query.queryKey;
        if (query.getObserversCount() === 0) {
            queryClient.removeQueries({ queryKey: key, exact: true });
            continue;
        }
        // Not loaded yet: the read in progress gets the newest anyway.
        if (query.state.data === undefined) continue;
        try {
            const fresh = await fetchPage(key[2] as number, "");
            queryClient.setQueryData<InfiniteData<ActivityPage, string>>(
                key,
                (old) => mergeHead(old, fresh),
            );
        } catch {
            // The list stays as it was; the next change tries again.
        }
    }
}
