import { coinsQuery } from "@/generated/coins.pql";
import { type ShownCoin, zShownCoin } from "@/lib/coins";

import { useLiveQuery } from "./use-live-query";

import { z } from "zod";

// A TOKEN'S COIN is the wallet's client plugin's to have (lib/coins.ts): a
// LIVE QUERY (src/queries/coins.graphql), answered at once from what the
// plugin keeps on this device and again when it has read a picture. The
// page decides nothing about whose picture is read: it names the tokens
// it shows.

const zCoins = z.array(zShownCoin);

/**
 * The fronts of the coins of these tokens, in the order given. `tokens`
 * undefined or empty: nothing is asked.
 */
export const useCoins = (
    user: string | null | undefined,
    tokens: readonly number[] | undefined,
) =>
    useLiveQuery(
        "coins",
        coinsQuery,
        user && tokens && tokens.length > 0 ? { tokens: [...tokens] } : undefined,
        user ?? null,
        (data): ShownCoin[] | undefined => (data.coins ? zCoins.parse(data.coins) : undefined),
    );

/** The front of one token's coin; undefined: not answered, or not asked. */
export const useCoin = (
    user: string | null | undefined,
    tokenId: number | undefined,
): ShownCoin | undefined => useCoins(user, tokenId === undefined ? undefined : [tokenId]).data?.[0];
