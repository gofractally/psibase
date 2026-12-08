
import { type Query, useQuery } from "@tanstack/react-query";

import {
    fetchBillingConfig,
    fetchBillingToken,
    fetchConsumedHistory,
    fetchResourcePricing,
    fetchUserBalances,
    fetchUserResources,
} from "@/lib/user-queries";

const meKey = (user: string | null | undefined, ...rest: unknown[]) =>
    ["me", user ?? "", ...rest] as const;

/**
 * Whether resource billing is configured, and the token it bills in.
 * Without it the resources sections of the dashboard are hidden.
 * Both facts are public, so they are read without prompting the user.
 */
export const useResourcesStatus = () => {
    const billing = useQuery({
        queryKey: ["me", "network", "billing-config"],
        queryFn: fetchBillingConfig,
        staleTime: 60_000,
    });
    const tokenId = billing.data?.token;
    const billingToken = useQuery({
        queryKey: ["me", "network", "billing-token", tokenId ?? null],
        queryFn: () => fetchBillingToken(tokenId!),
        enabled: tokenId !== undefined,
        staleTime: 5 * 60_000,
    });
    const hasBillingToken = !!billingToken.data;
    return {
        billingToken: billingToken.data ?? null,
        hasBillingToken,
        billingEnabled: !!billing.data?.enabled,
        feeReceiver: billing.data?.feeReceiver ?? null,
        resourcesAvailable: hasBillingToken,
        isPending:
            (billing.isPending && !billing.isError) ||
            (tokenId !== undefined &&
                billingToken.isPending &&
                !billingToken.isError),
    };
};

/** Current CPU / network / storage prices. Public; only meaningful once billing is initialized. */
export const useResourcePricing = (enabled = true) =>
    useQuery({
        queryKey: ["me", "network", "pricing"],
        queryFn: fetchResourcePricing,
        enabled,
        refetchInterval: 15_000,
    });

/**
 * Don't retry or keep polling a query the VirtualServer plugin has refused;
 * the UI shows a fallback instead.
 */
const pollUnlessRefused =
    (interval: number) =>
    <T>(query: Query<T, Error>) =>
        query.state.status === "error" ? false : interval;

export const useUserResources = (
    user: string | null | undefined,
    enabled = true,
) =>
    useQuery({
        queryKey: meKey(user, "resources"),
        queryFn: () => fetchUserResources(user!),
        enabled: !!user && enabled,
        retry: false,
        refetchInterval: pollUnlessRefused(15_000),
    });

export const useConsumedHistory = (
    user: string | null | undefined,
    enabled = true,
) =>
    useQuery({
        queryKey: meKey(user, "consumed"),
        queryFn: () => fetchConsumedHistory(user!, 200),
        enabled: !!user && enabled,
        retry: false,
        refetchInterval: pollUnlessRefused(20_000),
    });

/** The signed-in user's token balances; the token service asks the user first. */
export const useUserBalances = (user: string | null | undefined) =>
    useQuery({
        queryKey: meKey(user, "balances"),
        queryFn: fetchUserBalances,
        enabled: !!user,
        retry: false,
        refetchInterval: pollUnlessRefused(20_000),
    });
