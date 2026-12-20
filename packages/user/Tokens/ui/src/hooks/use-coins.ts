import { useCallback } from "react";

import { coinsQuery } from "@/generated/coins.pql";
import { type ShownCoin, zShownCoin } from "@/lib/coins";
import { callWalletAs } from "@/lib/plugin";

import { useLiveQuery } from "./use-live-query";

import { z } from "zod";

// A TOKEN'S COIN is the wallet's client plugin's to have (lib/coins.ts): a
// LIVE QUERY (src/queries/coins.graphql), answered at once from what the
// plugin keeps on this device and again when an issuer's plugin has drawn
// one. The page decides nothing about who is asked: it names the tokens
// it shows, and one call (`redraw_coin`) has a token's coins asked for
// once more.

const zCoins = z.array(zShownCoin);

/**
 * One side, at one size, of the coins of these tokens, in the order
 * given. `tokens` undefined or empty: nothing is asked (a back that
 * nobody turned to is never asked for).
 */
export const useCoins = (
    user: string | null | undefined,
    tokens: readonly number[] | undefined,
    side: number,
    detail: number,
) =>
    useLiveQuery(
        "coins",
        coinsQuery,
        user && tokens && tokens.length > 0 ? { tokens: [...tokens], side, detail } : undefined,
        user ?? null,
        (data): ShownCoin[] | undefined => (data.coins ? zCoins.parse(data.coins) : undefined),
    );

/** One side of one token's coin; undefined: not answered, or not asked. */
export const useCoin = (
    user: string | null | undefined,
    tokenId: number | undefined,
    side: number,
    detail: number,
): ShownCoin | undefined =>
    useCoins(user, tokenId === undefined ? undefined : [tokenId], side, detail).data?.[0];

/**
 * Has a token's coins forgotten on this device and asked of its issuer's
 * plugin once more: for a person who was told the drawing changed.
 */
export const useRedraw = (user: string) =>
    useCallback((token: number) => callWalletAs(user, "redraw_coin", { token }), [user]);
