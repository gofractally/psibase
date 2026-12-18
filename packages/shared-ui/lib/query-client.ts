import { QueryClient } from "@tanstack/react-query";

/**
 * NO READ THAT NOBODY ASKED FOR (gofractally/psibase#2583). The library's
 * own defaults read every query again when the window is focused, when the
 * network comes back and each time a component mounts, and ask a failed
 * read three more times on a clock. A page on this client reads when it
 * has nothing, when it was told its answer changed (`invalidateQueries`
 * after its own command or on its plugin's event) and when a person asks.
 *
 * A query that needs something else says so in its own options, where it
 * can be seen and counted.
 */
export const queryClient = new QueryClient({
    defaultOptions: {
        queries: {
            /** A return to the tab is no news of the chain. */
            refetchOnWindowFocus: false,
            /** Nor is the network's return. */
            refetchOnReconnect: false,
            /**
             * A mount reads what is stale (below), which is: nothing held, an
             * answer that failed, or an answer some command or event invalidated
             * while nothing showed it. `false` here would leave that last one
             * unread for ever.
             */
            refetchOnMount: true,
            /**
             * An answer that was read stays good until it is invalidated: not
             * read again because a component mounted. `initialData` is not an
             * answer (no read made it), so a query that holds only that is stale
             * and is read once, on mount, on a new key and when it is enabled.
             */
            staleTime: (query) =>
                query.state.dataUpdateCount === 0 ? 0 : Infinity,
            /**
             * A read that failed is asked once more, at once, and then says
             * so: one bounded second attempt, never on a clock. After that
             * it is asked again by a press, by the next mount (it holds
             * nothing) or by the next invalidate.
             */
            retry: 1,
            retryDelay: 0,
        },
    },
});
