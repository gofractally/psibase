import {
    type InfiniteData,
    type QueryClient,
    useInfiniteQuery,
    useQueryClient,
} from "@tanstack/react-query";

import { mergeHead, readUntilAt } from "@/lib/history-merge";
import QueryKey from "@/lib/query-keys";
import { type ActivityPage, zActivityPage } from "@/lib/schemas";

import { z } from "zod";

import { callWalletAs, camel } from "@/lib/plugin";

import { nameTokens } from "./use-tokens";

export const HISTORY_PAGE_SIZE = 25;

/** A page of the user's history, as the plugin answers a list. */
const zHistory = z.object({
    edges: z.array(z.object({ node: z.unknown(), cursor: z.string() })),
    pageInfo: z
        .object({ hasNextPage: z.boolean(), endCursor: z.string() })
        .passthrough(),
    block: z.number().int().default(0),
});

/** The page argument of a history read: `first` entries after `after`. */
export const historyFrom = (first: number, after: string) => ({
    first,
    after: after || null,
    last: null,
    before: null,
});

/** A page of history the plugin answered, as the pages hold one. */
export const activityPageOf = (said: unknown) => {
    const answer = zHistory.parse(said);
    return zActivityPage.parse({
        items: answer.edges.map((edge) => ({
            ...(camel(edge.node) as object),
            cursor: edge.cursor,
        })),
        next: answer.pageInfo.hasNextPage ? answer.pageInfo.endCursor : "",
        block: answer.block,
    });
};

/**
 * What the plugin answers of EVERY transfer of a token, for its issuer:
 * a page of them, or `kept` false where the token keeps no record of its
 * transfers (which is a state of the token, not a failure: the page is
 * then empty and nothing was asked of the node).
 */
export const tokenHistoryOf = (said: unknown) => {
    const answer = z.object({ kept: z.boolean(), rows: z.unknown() }).parse(said);
    return { kept: answer.kept, ...activityPageOf(answer.rows) };
};

const fetchPage = async (user: string, tokenId: number, after: string) => {
    const page = activityPageOf(
        await callWalletAs(user, "history", {
            token: tokenId,
            page: historyFrom(HISTORY_PAGE_SIZE, after),
        }),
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
 *
 * `enabled` false holds the first question back (the list that shows it
 * waits for its own first paint: see useAfterPaint).
 */
export const useHistory = (user: string, tokenId: number, enabled = true) => {
    const queryClient = useQueryClient();
    return useInfiniteQuery({
        queryKey: QueryKey.history(user, tokenId),
        enabled,
        queryFn: async ({ pageParam }) => {
            const page = await fetchPage(user, tokenId, pageParam);
            // A list that is first read just after the wallet was told of
            // a movement can be a block short like any other: it is read
            // again once this answer is in place.
            const block = wanted.get(user) ?? 0;
            if (pageParam === "" && page.block < block) {
                setTimeout(
                    () => void refreshHistoryHead(queryClient, user, block),
                    0,
                );
            }
            return page;
        },
        initialPageParam: "",
        getNextPageParam: (last) => last.next || undefined,
        staleTime: Infinity,
        refetchOnWindowFocus: false,
        refetchOnReconnect: false,
    });
};

/**
 * Reads the first page again for each history list on screen and puts the
 * new entries in front. Lists that are not on screen are dropped, and are
 * read when they are next shown. Returns the block the answers were read
 * at (the earliest, if they differ); `undefined` if nothing was read.
 */
async function refreshOnce(
    queryClient: QueryClient,
    user: string,
): Promise<number | undefined> {
    let at: number | undefined;
    const queries = queryClient
        .getQueryCache()
        .findAll({ queryKey: QueryKey.historyOf(user) });
    for (const query of queries) {
        const key = query.queryKey;
        if (query.getObserversCount() === 0) {
            queryClient.removeQueries({ queryKey: key, exact: true });
            continue;
        }
        // Not loaded yet: its own first read sees to it (`useHistory`).
        if (query.state.data === undefined) continue;
        try {
            const fresh = await fetchPage(user, key[2] as number, "");
            queryClient.setQueryData<InfiniteData<ActivityPage, string>>(
                key,
                (old) => mergeHead(old, fresh),
            );
            at = Math.min(at ?? fresh.block, fresh.block);
        } catch {
            // The list stays as it was; counted as not there yet, so that
            // it is read again.
            at = 0;
        }
    }
    return at;
}

// A history entry can be read once its block is the head (the node adopts
// a block's history with the block). The event that tells the wallet of a
// movement is sent before that, while the block is being built, so a read
// made because of the event is usually a block short. The answer says
// which block it was read at (the query service's `headBlock`), and the
// wallet knows which block its view has come to: the lists are read again
// while the first is before the second. A block is a second long, so the
// second or third read has it; the later waits are for a node that has
// fallen behind. (The supervisor does not answer these reads from what it
// remembers: an event empties and pauses that.)
const BEHIND_WAITS_MS = [400, 400, 600, 1000, 1500, 2500, 4000];
const latest = new Map<string, number>();
/** The newest block in which the wallet was shown that something moved. */
const wanted = new Map<string, number>();

/**
 * Brings the history lists on screen up to the block the live wallet has
 * come to, `block`, after it showed that something moved. A later call
 * takes over from an earlier one.
 */
export async function refreshHistoryHead(
    queryClient: QueryClient,
    user: string,
    block: number,
): Promise<void> {
    const turn = (latest.get(user) ?? 0) + 1;
    latest.set(user, turn);
    const upTo = Math.max(block, wanted.get(user) ?? 0);
    wanted.set(user, upTo);
    await readUntilAt(
        () => refreshOnce(queryClient, user),
        upTo,
        () => latest.get(user) === turn,
        BEHIND_WAITS_MS,
    );
}
