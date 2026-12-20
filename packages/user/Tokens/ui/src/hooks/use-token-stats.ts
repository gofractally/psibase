import { tokenStatsQuery } from "@/generated/tokenStats.pql";
import { written } from "@/lib/live";
import { zTokenStats } from "@/lib/stats";

import { useLiveQuery } from "./use-live-query";

/**
 * A token's public totals, as the client plugin answers them: a live
 * query, open while a page shows them. They change with every transfer of
 * anybody's; the plugin reads them again when something of the USER's
 * changed (nothing tells it of the others), and at no other time.
 */
export const useTokenStats = (tokenId: number | undefined) =>
    useLiveQuery(
        "tokenStats",
        tokenStatsQuery,
        tokenId !== undefined ? { id: tokenId } : undefined,
        null,
        (data) => (data.tokenStats ? zTokenStats.parse(written(data.tokenStats)) : null),
    );
