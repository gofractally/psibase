import { useQuery } from "@tanstack/react-query";

import { type AddressArg } from "@/lib/commands";
import QueryKey from "@/lib/query-keys";

import { callWalletAs, pluginAddress } from "@/lib/plugin";

import { activityPageOf, historyFrom } from "./use-history";

// (The rows of one token that the user is a party of were read here, for
// the addresses page. They are the wallet's client plugin's answer now,
// in three groups: hooks/use-groups.ts.)

/**
 * The history of one address: the movements in and out of it, newest
 * first. For a payment that waits these are the event that sent it and,
 * once it ended, the one that ended it, each with its own memo.
 */
export const useAddressHistory = (
    user: string,
    tokenId: number,
    address: AddressArg,
    enabled: boolean,
) =>
    useQuery({
        queryKey: QueryKey.addressHistory(user, tokenId, address),
        enabled,
        staleTime: 0,
        queryFn: async () =>
            activityPageOf(
                await callWalletAs(user, "address_history", {
                    token: tokenId,
                    address: pluginAddress(address),
                    page: historyFrom(25, ""),
                }),
            ),
    });
