import {
    type InfiniteData,
    type QueryClient,
    useInfiniteQuery,
} from "@tanstack/react-query";

import { mergeHead, readUntilSettled } from "@/lib/history-merge";
import QueryKey from "@/lib/query-keys";
import { type ActivityPage, zActivityPage } from "@/lib/schemas";

import { callPluginFunction, tokens2 } from "@shared/lib/plugins";

import { nameTokens } from "./use-tokens";

export const HISTORY_PAGE_SIZE = 25;

const fetchPage = async (tokenId: number, after: string) => {
    const page = zActivityPage.parse(
        await callPluginFunction(tokens2.queries.history, [
            tokenId,
            HISTORY_PAGE_SIZE,
            after,
        ]),
    );
    // An entry may be of a token the wallet no longer mentions.
    await nameTokens(page.items.map((item) => item.tokenId));
    return page;
};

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
 * read when they are next shown. Says whether any list gained an entry.
 */
async function refreshOnce(
    queryClient: QueryClient,
    user: string,
): Promise<boolean> {
    let gained = false;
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
                (old) => {
                    const merged = mergeHead(old, fresh);
                    if (merged !== old) gained = true;
                    return merged;
                },
            );
        } catch {
            // The list stays as it was; the next change tries again.
        }
    }
    return gained;
}

// The node stores a block's history a moment after it streams the block's
// events, so a read made the instant an event arrives can come back
// without the entry the event is about. Seen in a browser: of 24
// transfers in a row, the last was missing from the open list.
//
// And one read that gains an entry need not have gained the newest: the
// events of a block come a transaction at a time, and a read made between
// two of them, or one that an earlier call's read was still in flight
// for, brings the first movement and not the second. So the lists are
// read until a read that gains nothing follows one that gained. And that
// only counts once the node has had time to store what it announced: an
// event is sent when its transaction runs, its history is stored when the
// block it ends up in is done, and between the two there can be most of
// two blocks (seen: more than 1.7 s). A read before that which gains
// nothing says nothing if an earlier read gained an OLDER entry: stopping
// there lost the newest of two movements a second apart, and of a run of
// transfers now and then. So: reads at 0, 0.7, 2 and 3.5 s, not called
// caught up before 3 s, and once more at 6 s if nothing had come by then.
const RETRY_AFTER_MS = [0, 700, 1300, 1500, 2500];
const SETTLE_AFTER_MS = 3000;
const latest = new Map<string, number>();

/**
 * Brings the history lists on screen up to date after the live wallet
 * showed that something moved. It reads until the lists have gained
 * something and then gain nothing more, four or five times over a few
 * seconds; a later call takes over from an earlier one.
 */
export async function refreshHistoryHead(
    queryClient: QueryClient,
    user: string,
): Promise<void> {
    const turn = (latest.get(user) ?? 0) + 1;
    latest.set(user, turn);
    await readUntilSettled(
        () => refreshOnce(queryClient, user),
        () => latest.get(user) === turn,
        RETRY_AFTER_MS,
        undefined,
        SETTLE_AFTER_MS,
    );
}
