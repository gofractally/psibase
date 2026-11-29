import { useMemo } from "react";
import { useQueries, useQuery, type UseQueryResult } from "@tanstack/react-query";

import {
    fetchActivity,
    fetchActivityFeed,
    fetchActivityWith,
    fetchBookAuths,
    fetchFavorRelays,
    fetchCashQuotes,
    fetchCashVault,
    fetchWalletBalance,
    fetchTokenRelays,
    fetchCreditLines,
    fetchFxOffers,
    fetchObligations,
    fetchRoutingReady,
    fetchForwardOffers,
    fetchPayAuths,
    fetchRequests,
    fetchClaimOffers,
    fetchInvites,
    fetchTokenPrecision,
    type ActivityEvent,
    type FavorInvite,
    type FavorRelay,
    type BookAuth,
    type CashQuote,
    type CashVault,
    type TokenRelay,
    type ClaimOffer,
    type CreditLine,
    type FxOffer,
    type ForwardOffer,
    type Obligation,
    type PayAuth,
    type PayRequest,
} from "@/lib/graphql";
import { QueryKey } from "@/lib/query-keys";

import { useCurrentUser } from "@shared/hooks/use-current-user";

/** Re-checked now and then so the banner clears once the operator sets a key. */
export function useRoutingReady(): UseQueryResult<boolean, Error> {
    return useQuery({
        queryKey: QueryKey.routingReady(),
        queryFn: fetchRoutingReady,
        staleTime: 15_000,
        refetchInterval: 30_000,
    });
}

export function useBookAuths(): UseQueryResult<BookAuth[], Error> {
    const { data: user } = useCurrentUser();
    return useQuery({
        queryKey: QueryKey.bookAuths(user),
        queryFn: () => fetchBookAuths(user!),
        enabled: !!user,
    });
}

export function useCreditLines(): UseQueryResult<CreditLine[], Error> {
    const { data: user } = useCurrentUser();
    return useQuery({
        queryKey: QueryKey.creditLines(user),
        queryFn: () => fetchCreditLines(user!),
        enabled: !!user,
    });
}

export function useObligations(): UseQueryResult<Obligation[], Error> {
    const { data: user } = useCurrentUser();
    return useQuery({
        queryKey: QueryKey.obligations(user),
        queryFn: () => fetchObligations(user!),
        enabled: !!user,
    });
}

export function useActivity(
    counterparty: string | undefined,
    assetId: number | undefined,
    enabled: boolean,
): UseQueryResult<ActivityEvent[], Error> {
    const { data: user } = useCurrentUser();
    return useQuery({
        queryKey: QueryKey.activity(user, counterparty ?? "", assetId ?? 0),
        queryFn: () => fetchActivity(user!, counterparty!, assetId!),
        enabled: !!user && !!counterparty && assetId !== undefined && enabled,
    });
}

export function useActivityWith(
    counterparty: string | undefined,
): UseQueryResult<ActivityEvent[], Error> {
    const { data: user } = useCurrentUser();
    return useQuery({
        queryKey: QueryKey.activityWith(user, counterparty ?? ""),
        queryFn: () => fetchActivityWith(user!, counterparty!),
        enabled: !!user && !!counterparty,
        refetchInterval: 15_000,
    });
}

export function useActivityFeed(): UseQueryResult<ActivityEvent[], Error> {
    const { data: user } = useCurrentUser();
    return useQuery({
        queryKey: QueryKey.activityFeed(user),
        queryFn: () => fetchActivityFeed(user!),
        enabled: !!user,
        refetchInterval: 15_000,
    });
}

export function useForwardOffers(): UseQueryResult<ForwardOffer[], Error> {
    const { data: user } = useCurrentUser();
    return useQuery({
        queryKey: QueryKey.forwardOffers(user),
        queryFn: () => fetchForwardOffers(user!),
        enabled: !!user,
    });
}

export function useClaimOffers(): UseQueryResult<ClaimOffer[], Error> {
    const { data: user } = useCurrentUser();
    return useQuery({
        queryKey: QueryKey.claimOffers(user),
        queryFn: () => fetchClaimOffers(user!),
        enabled: !!user,
    });
}

export function useBuyClaimOffers() {
    return useClaimOffers();
}

export function useInvites(): UseQueryResult<FavorInvite[], Error> {
    const { data: user } = useCurrentUser();
    return useQuery({
        queryKey: QueryKey.invites(user),
        queryFn: () => fetchInvites(user!),
        enabled: !!user,
    });
}

export function useRequests(): UseQueryResult<PayRequest[], Error> {
    const { data: user } = useCurrentUser();
    return useQuery({
        queryKey: QueryKey.requests(user),
        queryFn: () => fetchRequests(user!),
        enabled: !!user,
    });
}

export function usePayAuths(): UseQueryResult<PayAuth[], Error> {
    const { data: user } = useCurrentUser();
    return useQuery({
        queryKey: QueryKey.payAuths(user),
        queryFn: () => fetchPayAuths(user!),
        enabled: !!user,
    });
}

/** One account's cash quotes. There is no list of everyone's. */
export function useCashQuotes(
    poster: string | null | undefined,
): UseQueryResult<CashQuote[], Error> {
    return useQuery({
        queryKey: QueryKey.cashQuotes(poster ?? ""),
        queryFn: () => fetchCashQuotes(poster!.trim()),
        enabled: !!poster?.trim(),
    });
}

/** Constant-product Favor relays. Omit `owner` for every relay. */
export function useFavorRelays(
    owner?: string | null,
): UseQueryResult<FavorRelay[], Error> {
    const all = owner === undefined;
    const key = all ? "*" : (owner ?? "");
    return useQuery({
        queryKey: QueryKey.favorRelays(key),
        queryFn: () => fetchFavorRelays(all ? undefined : owner ?? undefined),
        enabled: all || !!owner?.trim(),
    });
}

/** Favor↔token relays. Omit `owner` for every relay. */
export function useTokenRelays(
    owner?: string | null,
): UseQueryResult<TokenRelay[], Error> {
    const all = owner === undefined;
    const key = all ? "*" : (owner ?? "");
    return useQuery({
        queryKey: QueryKey.tokenRelays(key),
        queryFn: () => fetchTokenRelays(all ? undefined : owner ?? undefined),
        enabled: all || !!owner?.trim(),
    });
}

export function useCashVault(): UseQueryResult<CashVault[], Error> {
    const { data: user } = useCurrentUser();
    return useQuery({
        queryKey: QueryKey.cashVault(user),
        queryFn: () => fetchCashVault(user!),
        enabled: !!user,
    });
}

/** Tokens in your wallet, as a human decimal. Undefined until loaded. */
export function useWalletBalance(
    tokenId: number | undefined,
): UseQueryResult<string, Error> {
    const { data: user } = useCurrentUser();
    return useQuery({
        queryKey: QueryKey.walletBalance(user, tokenId ?? 0),
        queryFn: () => fetchWalletBalance(user!, tokenId!),
        enabled: !!user && tokenId !== undefined && tokenId > 0,
    });
}

export function useTokenPrecision(
    tokenId: number | undefined,
): UseQueryResult<number, Error> {
    return useQuery({
        queryKey: QueryKey.tokenPrecision(tokenId ?? 0),
        queryFn: () => fetchTokenPrecision(tokenId!),
        enabled: tokenId !== undefined && tokenId > 0,
        staleTime: 60_000,
    });
}

export function useTokenPrecisionMap(tokenIds: number[]): {
    precision: Map<number, number>;
    pending: ReadonlySet<number>;
    failed: ReadonlySet<number>;
} {
    const tokenKey = [...new Set(tokenIds.filter((id) => id > 0))]
        .sort((a, b) => a - b)
        .join(",");
    const unique = useMemo(
        () => (tokenKey ? tokenKey.split(",").map(Number) : []),
        [tokenKey],
    );
    const queries = useQueries({
        queries: unique.map((id) => ({
            queryKey: QueryKey.tokenPrecision(id),
            queryFn: () => fetchTokenPrecision(id),
            staleTime: 60_000,
        })),
    });
    return useMemo(() => {
        const precision = new Map<number, number>();
        const pending = new Set<number>();
        const failed = new Set<number>();
        unique.forEach((id, i) => {
            const query = queries[i];
            const value = query?.data;
            if (typeof value === "number") precision.set(id, value);
            else if (query?.isError) failed.add(id);
            else pending.add(id);
        });
        return { precision, pending, failed };
    }, [queries, unique]);
}

export function useFxOffers(): UseQueryResult<
    FxOffer[],
    Error
> {
    const { data: user } = useCurrentUser();
    return usePosterFxOffers(user);
}

/** FX quotes posted by `poster`, including another account's desk. */
export function usePosterFxOffers(
    poster: string | null | undefined,
): UseQueryResult<FxOffer[], Error> {
    return useQuery({
        queryKey: QueryKey.fxOffers(poster),
        queryFn: () => fetchFxOffers(poster!),
        enabled: !!poster,
    });
}
