import { useEffect, useRef, useState } from "react";

import { humanToRaw, rawToFixed } from "@/lib/amount";
import {
    type TokenSwapLeg,
    type TokenSwapPlanResult,
    fetchTokenSwapPlan,
} from "@/lib/graphql";
import { NO_ROUTE_MESSAGE, tallyErrorMessage } from "@/lib/tally-errors";

/** Percent below the quote that still fills, for a pool that moves meanwhile. */
export const SLIPPAGE_PERCENT = 1n;
export const NO_REACHABLE_POOL = "No reachable pool for this swap";

export type TokenSwapSide = "buy" | "sell";

/**
 * `buy`: you pay an IOU and receive tokens, through a sealed route to a pool
 * (`path_cash`). `sell`: you send tokens from your wallet (credited to Tally
 * once) for an IOU, directly from one or more pools or via a sealed route.
 * The network picks the pools; their owners are not shown.
 */
export type TokenSwapPlan =
    | TokenSalePlan
    | {
          side: "buy";
          route: string;
          hopCount: number;
          /** Raw IOU you are drawn for. */
          amountIn: string;
          /** Raw IOU you owe. More than `amountIn` only on a direct swap. */
          owed: string;
          /** Raw tokens you receive. */
          tokensOut: string;
          /** Human decimal floor that still fills. */
          minTokens: string;
      };

export type TokenSalePlan = {
    side: "sell";
    assetId: number;
    tokenId: number;
    /** Single direct sale (`tok_relay_in`). */
    owner: string | null;
    /** Sealed route for multi-hop sales (`tok_sell_path`). */
    route: string | null;
    /** Only populated for a split direct sale (`tok_split_in`). */
    legs: TokenSwapLeg[];
    hopCount: number;
    /** Human decimal tokens you send. */
    amountTokens: string;
    /** Raw IOU you receive. */
    tallyOut: string;
    /** Human decimal floor for display and single direct sales. */
    minTally: string;
    /** Raw aggregate floor for routed and split sales. */
    minReturnRaw: string;
};

// Exactly `precision` fraction digits: the chain rejects a longer fraction.
const plain = (raw: bigint, precision: number) => rawToFixed(raw, precision);

const floorForSlippage = (raw: bigint) =>
    (raw * (100n - SLIPPAGE_PERCENT)) / 100n;

function validSale(
    plan: TokenSwapPlanResult,
    amountRaw: bigint,
    user: string,
): boolean {
    const { owner, route, hopCount, legs } = plan;
    if (
        BigInt(plan.amountIn) !== amountRaw ||
        BigInt(plan.tokens) !== amountRaw
    ) {
        return false;
    }
    if (!legs.length) {
        return owner !== null
            ? owner !== user && route === null && hopCount === 0
            : route !== null && hopCount > 0;
    }
    if (owner !== null || route !== null || hopCount !== 0 || legs.length < 2) {
        return false;
    }
    // For a fixed pair each owner identifies one pool, excluding our own.
    const owners = new Set([user]);
    let tokens = 0n;
    let owed = 0n;
    for (const leg of legs) {
        if (owners.has(leg.owner)) return false;
        owners.add(leg.owner);
        tokens += BigInt(leg.tokens);
        owed += BigInt(leg.owed);
    }
    return tokens === amountRaw && owed === BigInt(plan.owed);
}

function planErrorMessage(message: string): string {
    const text = tallyErrorMessage(message);
    if (text === NO_ROUTE_MESSAGE || /^no pool you can reach\b/i.test(text)) {
        return NO_REACHABLE_POOL;
    }
    if (/^no pool can fill\b/i.test(text)) {
        return "No pool can fill this amount. Try a different amount.";
    }
    return text;
}

/**
 * Prices a swap between an IOU and a token. Debounced like the IOU swap. The
 * query service picks the best fill you can use.
 */
export function useTokenSwapQuote(draft: {
    user: string | null | undefined;
    side: TokenSwapSide | null;
    assetId: number | null;
    tokenId: number | null;
    /** Human decimal, in what you pay: the IOU when buying, tokens when selling. */
    amount: string;
    assetPrecision: number;
    tokenPrecision: number | undefined;
    maxHops: number;
}): {
    plan: TokenSwapPlan | null;
    searching: boolean;
    error: string | null;
    refresh: () => void;
} {
    const {
        user,
        side,
        assetId,
        tokenId,
        amount,
        assetPrecision,
        tokenPrecision,
        maxHops,
    } = draft;
    // An edit must hide the old plan on render, before the effect clears it.
    const [revision, setRevision] = useState(0);
    const key = JSON.stringify([draft, revision]);
    const [quote, setQuote] = useState<{
        key: string;
        plan: TokenSwapPlan;
    } | null>(null);
    const [searching, setSearching] = useState(false);
    const [error, setError] = useState<{ key: string; message: string } | null>(
        null,
    );
    const generation = useRef(0);

    useEffect(() => {
        const id = ++generation.current;
        setQuote(null);
        setError(null);
        if (
            !user ||
            !side ||
            assetId == null ||
            tokenId == null ||
            tokenPrecision === undefined ||
            !amount.trim()
        ) {
            setSearching(false);
            return;
        }
        const human = amount.trim();
        const precision = side === "buy" ? assetPrecision : tokenPrecision;
        const amountRaw = humanToRaw(human, precision);
        if (amountRaw <= 0n || (human.split(".")[1]?.length ?? 0) > precision) {
            setSearching(false);
            return;
        }

        const run = async (): Promise<TokenSwapPlan> => {
            const found = await fetchTokenSwapPlan(
                assetId,
                tokenId,
                human,
                side === "sell",
                maxHops,
            );
            if (side === "buy") {
                if (
                    !found.route ||
                    found.owner !== null ||
                    found.legs.length ||
                    found.hopCount < 1 ||
                    found.hopCount > maxHops ||
                    BigInt(found.amountIn) !== amountRaw ||
                    BigInt(found.owed) < amountRaw ||
                    (found.hopCount > 1 && BigInt(found.owed) !== amountRaw)
                ) {
                    throw new Error("Invalid swap quote. Try again.");
                }
                const tokensOut = BigInt(found.tokens);
                return {
                    side: "buy",
                    route: found.route,
                    hopCount: found.hopCount,
                    amountIn: found.amountIn,
                    owed: found.owed,
                    tokensOut: tokensOut.toString(),
                    minTokens: plain(
                        floorForSlippage(tokensOut),
                        tokenPrecision,
                    ),
                };
            }
            if (!validSale(found, amountRaw, user)) {
                throw new Error("Invalid swap quote. Try again.");
            }
            const tallyOut = BigInt(found.owed);
            const minRaw = floorForSlippage(tallyOut);
            return {
                side: "sell",
                assetId,
                tokenId,
                owner: found.owner,
                route: found.route,
                legs: found.legs,
                hopCount: found.hopCount,
                amountTokens: human,
                tallyOut: tallyOut.toString(),
                minTally: plain(minRaw, assetPrecision),
                minReturnRaw: minRaw.toString(),
            };
        };

        setSearching(true);
        const timer = window.setTimeout(() => {
            run()
                .then((next) => {
                    if (generation.current !== id) return;
                    setQuote({ key, plan: next });
                    setError(null);
                })
                .catch((e: unknown) => {
                    if (generation.current !== id) return;
                    setQuote(null);
                    setError({
                        key,
                        message: planErrorMessage(
                            e instanceof Error ? e.message : String(e),
                        ),
                    });
                })
                .finally(() => {
                    if (generation.current === id) setSearching(false);
                });
        }, 400);
        return () => window.clearTimeout(timer);
    }, [
        user,
        side,
        assetId,
        tokenId,
        amount,
        assetPrecision,
        tokenPrecision,
        maxHops,
        key,
    ]);

    return {
        plan: quote?.key === key ? quote.plan : null,
        searching,
        error: error?.key === key ? error.message : null,
        refresh: () => setRevision((n) => n + 1),
    };
}
