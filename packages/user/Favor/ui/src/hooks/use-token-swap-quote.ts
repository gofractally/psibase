import { useEffect, useRef, useState } from "react";

import { useTokenRelays } from "@/hooks/use-favor-data";
import { useQuotePath } from "@/hooks/use-favor-mutations";
import { formatRawAmount, humanToRaw } from "@/lib/amount";
import { NO_ROUTE_MESSAGE, favorErrorMessage } from "@/lib/favor-errors";
import { fetchTokenSwapQuote, type TokenRelay } from "@/lib/graphql";
import { tokenLabel } from "@/lib/token";

/** Pools whose route and curve are priced for one swap. The best one wins. */
const MAX_POOLS = 4;
/** Percent below the quote that still fills, for a pool that moves meanwhile. */
const SLIPPAGE_PERCENT = 1n;

export type TokenSwapSide = "buy" | "sell";

/**
 * `buy`: you pay an IOU and receive tokens, through a route to the pool's
 * owner (`path_cash`). `sell`: you send tokens from your wallet (credited to
 * Favor first) and the owner owes you the IOU (`tok_relay_in`), which needs
 * no route.
 */
export type TokenSwapPlan =
    | {
          side: "buy";
          owner: string;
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
      }
    | {
          side: "sell";
          owner: string;
          /** Human decimal tokens you send. */
          amountTokens: string;
          /** Raw tokens you send. */
          tokensIn: string;
          /** Raw IOU the owner will owe you. */
          favorOut: string;
          /** Human decimal floor that still fills. */
          minFavor: string;
      };

const plain = (raw: bigint, precision: number) =>
    formatRawAmount(raw.toString(), precision).replace(/,/g, "");

const floorForSlippage = (raw: bigint) => (raw * (100n - SLIPPAGE_PERCENT)) / 100n;

/** Constant-product estimate. Only used to decide which pools to price. */
function estimateOut(reserveIn: bigint, reserveOut: bigint, amount: bigint) {
    if (reserveIn <= 0n || reserveOut <= 0n || amount <= 0n) return 0n;
    return (reserveOut * amount) / (reserveIn + amount);
}

function byRank<T extends { rank: bigint }>(a: T, b: T) {
    return a.rank > b.rank ? -1 : a.rank < b.rank ? 1 : 0;
}

/**
 * Prices a swap between an IOU and a token against the pools people have
 * posted. Debounced like the IOU swap. Picks the pool that pays the most that
 * you can actually use.
 */
export function useTokenSwapQuote({
    user,
    side,
    assetId,
    tokenId,
    amount,
    assetPrecision,
    tokenPrecision,
    maxHops,
}: {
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
} {
    const { data: pools } = useTokenRelays();
    const { mutateAsync: quotePath } = useQuotePath();
    const [plan, setPlan] = useState<TokenSwapPlan | null>(null);
    const [searching, setSearching] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const generation = useRef(0);

    useEffect(() => {
        const id = ++generation.current;
        setPlan(null);
        setError(null);
        if (
            !user ||
            !side ||
            assetId == null ||
            tokenId == null ||
            tokenPrecision === undefined ||
            !pools ||
            !amount.trim()
        ) {
            setSearching(false);
            return;
        }
        const amountRaw = humanToRaw(
            amount,
            side === "buy" ? assetPrecision : tokenPrecision,
        );
        if (amountRaw <= 0n) {
            setSearching(false);
            return;
        }
        const candidates = pools.filter(
            (pool: TokenRelay) =>
                pool.assetId === assetId &&
                pool.tokenId === tokenId &&
                pool.owner !== user,
        );
        if (candidates.length === 0) {
            setError(`No pool swaps this IOU for ${tokenLabel(tokenId)}.`);
            setSearching(false);
            return;
        }

        const ranked = candidates
            .map((pool: TokenRelay) => {
                const reserveFavor = humanToRaw(
                    pool.reserveFavor,
                    assetPrecision,
                );
                const reserveTokens = humanToRaw(
                    pool.tokenReserve,
                    tokenPrecision,
                );
                return {
                    pool,
                    rank:
                        side === "buy"
                            ? estimateOut(reserveFavor, reserveTokens, amountRaw)
                            : estimateOut(reserveTokens, reserveFavor, amountRaw),
                };
            })
            .filter((c) => c.rank > 0n)
            .sort(byRank)
            .slice(0, MAX_POOLS);

        const buy = async (): Promise<TokenSwapPlan> => {
            const tried = await Promise.all(
                ranked.map(async ({ pool }) => {
                    try {
                        const route = await quotePath({
                            fromAccount: user,
                            toAccount: pool.owner,
                            amount: amount.trim(),
                            fromAsset: assetId,
                            toAsset: assetId,
                            maxHops,
                        });
                        // A one-hop path hands the pool exactly what you
                        // send. A longer one hands it what is left after fees.
                        const favorIn =
                            route.hopCount <= 1
                                ? BigInt(route.amountIn)
                                : BigInt(route.amountOut);
                        const swap = await fetchTokenSwapQuote(
                            pool.owner,
                            assetId,
                            tokenId,
                            favorIn.toString(),
                            false,
                        );
                        return { pool, route, swap };
                    } catch {
                        return null;
                    }
                }),
            );
            const found = tried
                .filter((t): t is NonNullable<typeof t> => t !== null)
                .map((t) => ({ ...t, rank: BigInt(t.swap.tokens) }))
                .sort(byRank);
            const best = found[0];
            if (!best) throw new Error(NO_ROUTE_MESSAGE);
            const tokensOut = BigInt(best.swap.tokens);
            return {
                side: "buy",
                owner: best.pool.owner,
                route: best.route.route,
                hopCount: best.route.hopCount,
                amountIn: best.route.amountIn,
                owed:
                    best.route.hopCount <= 1
                        ? best.swap.owed
                        : best.route.amountIn,
                tokensOut: tokensOut.toString(),
                minTokens: plain(floorForSlippage(tokensOut), tokenPrecision),
            };
        };

        const sell = async (): Promise<TokenSwapPlan> => {
            const tried = await Promise.all(
                ranked.map(async ({ pool }) => {
                    try {
                        const swap = await fetchTokenSwapQuote(
                            pool.owner,
                            assetId,
                            tokenId,
                            amountRaw.toString(),
                            true,
                        );
                        return { pool, swap };
                    } catch {
                        return null;
                    }
                }),
            );
            const found = tried
                .filter((t): t is NonNullable<typeof t> => t !== null)
                .map((t) => ({ ...t, rank: BigInt(t.swap.owed) }))
                .sort(byRank);
            const best = found[0];
            if (!best || best.rank <= 0n) {
                throw new Error("No pool can fill that many tokens.");
            }
            return {
                side: "sell",
                owner: best.pool.owner,
                amountTokens: amount.trim(),
                tokensIn: amountRaw.toString(),
                favorOut: best.swap.owed,
                minFavor: plain(floorForSlippage(best.rank), assetPrecision),
            };
        };

        setSearching(true);
        const timer = window.setTimeout(() => {
            (side === "buy" ? buy() : sell())
                .then((next) => {
                    if (generation.current !== id) return;
                    setPlan(next);
                    setError(null);
                })
                .catch((e: unknown) => {
                    if (generation.current !== id) return;
                    setPlan(null);
                    setError(
                        favorErrorMessage(
                            e instanceof Error ? e.message : String(e),
                        ),
                    );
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
        pools,
        maxHops,
        quotePath,
    ]);

    return { plan, searching, error };
}
